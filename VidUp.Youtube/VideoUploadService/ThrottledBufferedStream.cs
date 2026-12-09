using System;
using System.Buffers;
using System.IO;
using System.Threading;
using System.Threading.Channels;
using System.Threading.Tasks;

namespace Drexel.VidUp.Youtube.VideoUploadService
{
    //Producer/consumer streaming wrapper around the video file (reworked, P-1/P-2):
    //the fill task rents pooled 1 MiB buffers and hands them to the consumer
    //through a bounded channel (capacity 4), so at most ~6 MiB is ever in flight
    //and no per-chunk allocation or extra copy happens (previously a fresh
    //100 MiB scratch array plus a 50 MiB copy per chunk were allocated for every
    //chunk, ~2 GiB of LOH churn per GiB uploaded). Throttle history lives in a
    //fixed 544-slot ring buffer scanned in place, replacing the per-Read LINQ
    //snapshots over a dictionary (BUG-29's lock-safe but allocation-heavy shape).
    //ReadAsync waits asynchronously and paces with Task.Delay instead of
    //Thread.Sleep, so a throttled upload neither parks a thread pool thread
    //nor ignores cancellation; the synchronous Read keeps the same semantics
    //for sync callers. The BUG-03 contract is unchanged: a failing base stream
    //surfaces as IOException on the consuming side instead of hanging it.
    public class ThrottledBufferedStream : Stream
    {
        private const int tickDivider = 312500;
        private const int historyForUploadInSeconds = 3;
        //32 slots per second to keep the slot count stable and reduced independent from upload speeds
        private const int timeSlotMultiplierForSeconds = 10000000 / ThrottledBufferedStream.tickDivider;
        private const int keepHistoryForInSeconds = 17;
        private const int historyForStatsInSeconds = 15;

        private const int chunkSize = 1024 * 1024;
        private const int channelCapacity = 4;

        private struct BufferChunk
        {
            public byte[] Buffer;
            public int Length;
        }

        private readonly Channel<BufferChunk> bufferChannel =
            Channel.CreateBounded<BufferChunk>(new BoundedChannelOptions(channelCapacity)
            {
                SingleWriter = true,
                SingleReader = true,
                AllowSynchronousContinuations = false
            });

        private int readBuffer;

        private BufferChunk? currentData;
        private int currentDataPosition;

        private Stream baseStream;
        private long position;

        //set by the fill task when reading the base stream failed, so the consuming
        //side can fail the upload instead of waiting forever (BUG-03)
        private volatile Exception fillException;
        private volatile bool disposed;

        private long maximumBytesPerSecondRead;

        //ring buffer of per-time-slot byte counts: 32 slots/second for
        //keepHistoryForInSeconds seconds. Guarded by ringLock; scans filter by
        //slot key, so entries expire by key comparison and are overwritten when
        //their slot index comes around again - no cleanup pass and no allocation.
        private const int ringSize = keepHistoryForInSeconds * (10000000 / tickDivider);
        private readonly long[] slotKeys = new long[ringSize];
        private readonly long[] slotValues = new long[ringSize];
        private readonly object ringLock = new object();

        private long currentTimeSlot
        {
            get
            {
                return DateTime.Now.Ticks / ThrottledBufferedStream.tickDivider; //divides second in 32 parts
            }
        }

        public int ReadBuffer
        {
            get => this.readBuffer;
        }

        public int CurrentSpeedInBytesPerSecond
        {
            get
            {
                long slotNow = this.currentTimeSlot;
                long historyTicks = slotNow - ThrottledBufferedStream.historyForStatsInSeconds * ThrottledBufferedStream.timeSlotMultiplierForSeconds;

                long sum = 0;
                long minTimeSlot = long.MaxValue;
                lock (this.ringLock)
                {
                    for (int i = 0; i < ThrottledBufferedStream.ringSize; i++)
                    {
                        long key = this.slotKeys[i];
                        if (key == long.MinValue)
                        {
                            continue;
                        }

                        if (key < minTimeSlot)
                        {
                            minTimeSlot = key;
                        }

                        if (key > historyTicks)
                        {
                            sum += this.slotValues[i];
                        }
                    }
                }

                if (minTimeSlot == long.MaxValue)
                {
                    return 0;
                }

                if (minTimeSlot > historyTicks)
                {
                    TimeSpan duration = DateTime.Now - new DateTime(minTimeSlot * ThrottledBufferedStream.tickDivider);
                    if (duration.TotalMilliseconds <= 0)
                    {
                        return 0;
                    }

                    //long arithmetic: the int sum overflowed at sustained speeds
                    //above about 143 MB/s within the 15 second history (BUG-29)
                    return (int)((sum / duration.TotalMilliseconds) * 1000);
                }
                else
                {
                    return (int)(sum / ThrottledBufferedStream.historyForStatsInSeconds);
                }
            }
        }

        public long MaximumBytesPerSecond
        {
            get
            {
                return Interlocked.Read(ref this.maximumBytesPerSecondRead);
            }
            set
            {
                if (Interlocked.Read(ref this.maximumBytesPerSecondRead) != value)
                {
                    if (value < 0)
                    {
                        throw new ArgumentOutOfRangeException("maximumBytesPerSecond", value, "The maximum number of bytes per second can't be negative.");
                    }

                    Interlocked.Exchange(ref this.maximumBytesPerSecondRead, value);
                }
            }
        }

        public override bool CanRead
        {
            get
            {
                return this.baseStream.CanRead;
            }
        }

        public override bool CanSeek
        {
            get
            {
                return false;
            }
        }

        public override bool CanWrite
        {
            get
            {
                return false;
            }
        }

        public override long Length
        {
            get
            {
                return this.baseStream.Length;
            }
        }

        public int LeReadBufferngth
        {
            get
            {
                return this.readBuffer;
            }
        }

        public override long Position
        {
            get
            {
                //cross-thread reads (timer/display) must not see a torn value
                return Interlocked.Read(ref this.position);
            }
            set
            {
                throw new NotSupportedException("Seeking not supported");
            }
        }

        public ThrottledBufferedStream(string filePath, long position, long maximumBytesPerSecond)
            : this(filePath == null ? null : new FileStream(filePath, FileMode.Open, FileAccess.Read, FileShare.Read, 128 * 1024, FileOptions.SequentialScan), position, maximumBytesPerSecond, filePath == null)
        {
        }

        public ThrottledBufferedStream(Stream baseStream, long position, long maximumBytesPerSecond)
            : this(baseStream, position, maximumBytesPerSecond, false)
        {
        }

        private ThrottledBufferedStream(Stream baseStream, long position, long maximumBytesPerSecond, bool filePathWasNull)
        {
            if (ThrottledBufferedStream.historyForUploadInSeconds > ThrottledBufferedStream.keepHistoryForInSeconds)
            {
                throw new InvalidOperationException("History not long enough for upload throttling.");
            }

            if (ThrottledBufferedStream.historyForStatsInSeconds > ThrottledBufferedStream.keepHistoryForInSeconds)
            {
                throw new InvalidOperationException("History not long enough for stats.");
            }

            if (baseStream == null)
            {
                throw new ArgumentNullException(filePathWasNull ? "filePath" : "baseStream");
            }

            if (maximumBytesPerSecond < 0)
            {
                throw new ArgumentOutOfRangeException("maximumBytesPerSecond", maximumBytesPerSecond, "The maximum number of bytes per second can't be negative.");
            }

            for (int i = 0; i < ThrottledBufferedStream.ringSize; i++)
            {
                this.slotKeys[i] = long.MinValue;
            }

            this.baseStream = baseStream;
            if (this.baseStream.CanSeek)
            {
                this.baseStream.Position = position;
            }

            this.position = position;
            this.maximumBytesPerSecondRead = maximumBytesPerSecond;

            Task.Run(this.fillMemoryBuffer);
        }

        public override void Flush()
        {
            this.baseStream.Flush();
        }

        public override int Read(byte[] buffer, int offset, int count)
        {
            if (count < 0)
            {
                throw new ArgumentOutOfRangeException("count", "Count cannot be negative.");
            }

            if (count == 0)
            {
                return 0;
            }

            if (buffer == null)
            {
                throw new ArgumentNullException("buffer");
            }

            if (offset + count > buffer.Length)
            {
                throw new ArgumentException("Read would exceed buffer length due to offset and count values.");
            }

            if (offset < 0)
            {
                throw new ArgumentOutOfRangeException("offset", "Offset cannot be negative.");
            }

            //synchronous adapter over the async core: a sync caller expects to
            //block (including while throttled), and GetResult unwraps the
            //original exception instead of an AggregateException.
            return this.readAsyncCore(new Memory<byte>(buffer, offset, count), CancellationToken.None).AsTask().GetAwaiter().GetResult();
        }

        public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default)
        {
            if (buffer.Length == 0)
            {
                return 0;
            }

            return await this.readAsyncCore(buffer, cancellationToken).ConfigureAwait(false);
        }

        private async ValueTask<int> readAsyncCore(Memory<byte> buffer, CancellationToken cancellationToken)
        {
            if (this.disposed)
            {
                throw new ObjectDisposedException(nameof(ThrottledBufferedStream));
            }

            if (this.readBuffer <= 0)
            {
                this.readBuffer = buffer.Length;
            }

            long currentTimeSlotInternal = this.currentTimeSlot;

            await this.throttleAsync(currentTimeSlotInternal, cancellationToken).ConfigureAwait(false);

            int bytesRead = await this.readInternalAsync(buffer, cancellationToken).ConfigureAwait(false);
            if (bytesRead > 0)
            {
                Interlocked.Add(ref this.position, bytesRead);
                this.recordBytes(currentTimeSlotInternal, bytesRead);
            }

            return bytesRead;
        }

        private void recordBytes(long timeSlot, int bytesRead)
        {
            lock (this.ringLock)
            {
                int index = (int)(timeSlot % ThrottledBufferedStream.ringSize);
                if (this.slotKeys[index] != timeSlot)
                {
                    this.slotKeys[index] = timeSlot;
                    this.slotValues[index] = 0;
                }

                this.slotValues[index] += bytesRead;
            }
        }

        private void fillMemoryBuffer()
        {
            try
            {
                while (true)
                {
                    byte[] buffer = ArrayPool<byte>.Shared.Rent(ThrottledBufferedStream.chunkSize);
                    int bytesRead;
                    try
                    {
                        bytesRead = this.baseStream.Read(buffer, 0, buffer.Length);
                    }
                    catch (ObjectDisposedException)
                    {
                        //the stream was disposed while filling, nothing to report to the consumer
                        ArrayPool<byte>.Shared.Return(buffer);
                        return;
                    }
                    catch (Exception e)
                    {
                        //remember the failure so the consuming side throws it instead of waiting forever (BUG-03)
                        this.fillException = e;
                        ArrayPool<byte>.Shared.Return(buffer);
                        return;
                    }

                    if (bytesRead == 0)
                    {
                        ArrayPool<byte>.Shared.Return(buffer);
                        return;
                    }

                    try
                    {
                        //blocks while the bounded channel is full; completion by
                        //Dispose makes this throw ChannelClosedException instead
                        this.bufferChannel.Writer.WriteAsync(new BufferChunk { Buffer = buffer, Length = bytesRead }).AsTask().GetAwaiter().GetResult();
                    }
                    catch (ChannelClosedException)
                    {
                        ArrayPool<byte>.Shared.Return(buffer);
                        return;
                    }
                }
            }
            finally
            {
                this.bufferChannel.Writer.TryComplete();
            }
        }

        private async ValueTask<int> readInternalAsync(Memory<byte> buffer, CancellationToken cancellationToken)
        {
            while (true)
            {
                if (this.currentData == null || this.currentDataPosition >= this.currentData.Value.Length)
                {
                    this.releaseCurrentChunk();

                    bool available;
                    try
                    {
                        available = await this.bufferChannel.Reader.WaitToReadAsync(cancellationToken).ConfigureAwait(false);
                    }
                    catch (ChannelClosedException)
                    {
                        available = false;
                    }

                    if (!available)
                    {
                        //writer completed and channel is empty: either the base
                        //stream is fully read or filling failed, in which case
                        //the failure is surfaced instead of silently pretending
                        //the stream ended (BUG-03)
                        if (this.fillException != null)
                        {
                            throw new IOException("Reading the underlying stream failed, see inner exception.", this.fillException);
                        }

                        return 0;
                    }

                    if (!this.bufferChannel.Reader.TryRead(out BufferChunk chunk))
                    {
                        //single reader: a failed TryRead right after a successful
                        //wait can only be a racing completion; loop to re-evaluate
                        continue;
                    }

                    this.currentData = chunk;
                    this.currentDataPosition = 0;
                }

                int bytesToCopy = Math.Min(buffer.Length, this.currentData.Value.Length - this.currentDataPosition);
                this.currentData.Value.Buffer.AsSpan(this.currentDataPosition, bytesToCopy).CopyTo(buffer.Span);
                this.currentDataPosition += bytesToCopy;

                if (this.currentDataPosition >= this.currentData.Value.Length)
                {
                    this.releaseCurrentChunk();
                }

                return bytesToCopy;
            }
        }

        private void releaseCurrentChunk()
        {
            if (this.currentData != null)
            {
                ArrayPool<byte>.Shared.Return(this.currentData.Value.Buffer);
                this.currentData = null;
                this.currentDataPosition = 0;
            }
        }

        public override long Seek(long offset, SeekOrigin origin)
        {
            throw new NotSupportedException("Seeking not supported");
        }

        public override void SetLength(long value)
        {
            throw new NotSupportedException("Writing not supported");
        }

        public override void Write(byte[] buffer, int offset, int count)
        {
            throw new NotSupportedException("Writing not supported");
        }

        public override string ToString()
        {
            return this.baseStream.ToString();
        }

        public override void Close()
        {
            this.baseStream.Close();
            base.Close();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && !this.disposed)
            {
                this.disposed = true;

                //unblock a consumer waiting in WaitToReadAsync and a fill task
                //waiting for channel space (BUG-03). Completing the writer (not
                //disposing a collection) means the consumer wakes up cleanly
                //with "no more data" instead of an ObjectDisposedException race.
                this.bufferChannel.Writer.TryComplete();
            }

            this.baseStream.Dispose();
            base.Dispose(disposing);
        }

        //Returns how long to pause before reading more so the 3-second history
        //stays at or below the configured maximum, capped at 2 seconds to keep
        //throttling continuously adjustable and the GUI responsive. Scanning
        //the 96 ring slots of the last 3 seconds replaces the previous
        //Where().ToArray() snapshot on every read.
        private int throttleDelayMilliseconds(long currentTimeSlotInternal)
        {
            long maximumBytesPerSecond = Interlocked.Read(ref this.maximumBytesPerSecondRead);
            if (maximumBytesPerSecond <= 0)
            {
                return 0;
            }

            long minHistoryTimeSlot = currentTimeSlotInternal - ThrottledBufferedStream.historyForUploadInSeconds * ThrottledBufferedStream.timeSlotMultiplierForSeconds;

            long byteCountRead = 0;
            int historyEntries = 0;
            lock (this.ringLock)
            {
                for (int i = 0; i < ThrottledBufferedStream.ringSize; i++)
                {
                    if (this.slotKeys[i] > minHistoryTimeSlot)
                    {
                        byteCountRead += this.slotValues[i];
                        historyEntries++;
                    }
                }
            }

            if (historyEntries <= 1)
            {
                return 0;
            }

            long targetBytesInHistory = maximumBytesPerSecond * ThrottledBufferedStream.historyForUploadInSeconds;
            if (byteCountRead <= targetBytesInHistory)
            {
                return 0;
            }

            long bytesTooMuch = byteCountRead - targetBytesInHistory;
            float sleep = (float)bytesTooMuch / maximumBytesPerSecond;
            int toSleep = (int)(sleep * 1000);

            if (toSleep <= 1)
            {
                return 0;
            }

            return Math.Min(toSleep, 2000);
        }

        private async ValueTask throttleAsync(long currentTimeSlotInternal, CancellationToken cancellationToken)
        {
            int delay = this.throttleDelayMilliseconds(currentTimeSlotInternal);
            if (delay > 0)
            {
                //async pacing: no thread is parked while throttled and a stop
                //request cancels the wait immediately (P-2)
                await Task.Delay(delay, cancellationToken).ConfigureAwait(false);
            }
        }
    }
}

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Drexel.VidUp.Business;
using Drexel.VidUp.Json.Content;
using Drexel.VidUp.Json.Settings;
using Drexel.VidUp.Utils;
using Drexel.VidUp.Youtube.AuthenticationService;
using Drexel.VidUp.Youtube.Http;
using Drexel.VidUp.Youtube.VideoUploadService.Data;
using HeyRed.Mime;
using Newtonsoft.Json;

namespace Drexel.VidUp.Youtube.VideoUploadService
{
    public class YoutubeVideoUploadService
    {
        private static string videoUploadEndpoint = "https://www.googleapis.com/upload/youtube/v3/videos";

        //to set max upload speed while running
        private static ThrottledBufferedStream stream = null;
        private static long maxUploadInBytesPerSecond = 0;

        public static long MaxUploadInBytesPerSecond
        {
            set
            {
                Tracer.Write($"YoutubeVideoUploadService.MaxUploadInBytesPerSecond: Sart, setting MaxUploadInBytesPerSecond: {value}.");
                YoutubeVideoUploadService.maxUploadInBytesPerSecond = value;
                ThrottledBufferedStream stream = YoutubeVideoUploadService.stream;
                if (stream != null)
                {
                    Tracer.Write($"YoutubeVideoUploadService.MaxUploadInBytesPerSecond:Setting throttle in stream.");
                    stream.MaximumBytesPerSecond = value;
                }
                else
                {
                    Tracer.Write($"YoutubeVideoUploadService.MaxUploadInBytesPerSecond: No upload stream.");
                }

                Tracer.Write($"YoutubeVideoUploadService.MaxUploadInBytesPerSecond: End.");
            }
        }

        public static long CurrentSpeedInBytesPerSecond
        {
            get
            {
                ThrottledBufferedStream stream = YoutubeVideoUploadService.stream;
                if (stream != null)
                {
                    return stream.CurrentSpeedInBytesPerSecond;
                }

                return 0;
            }
        }

        public static long? CurrentPosition
        {
            get
            {
                ThrottledBufferedStream stream = YoutubeVideoUploadService.stream;
                if (stream != null)
                {
                    return stream.Position;
                }

                return null;
            }
        }

        //Replaces the current upload stream and disposes the replaced one, so retries
        //do not leak the file handle and the stream buffers (BUG-15). The field stays
        //static because the progress display reads it through the static accessors
        //above, but its lifecycle is now owned here instead of a using on the first
        //instance only.
        private static void setStream(ThrottledBufferedStream newStream)
        {
            ThrottledBufferedStream oldStream = YoutubeVideoUploadService.stream;
            YoutubeVideoUploadService.stream = newStream;
            if (oldStream != null && !object.ReferenceEquals(oldStream, newStream))
            {
                oldStream.Dispose();
            }
        }

        private static void clearStream()
        {
            YoutubeVideoUploadService.setStream(null);
        }

        public static async Task<UploadResult> UploadAsync(Upload upload, Action<Upload> resumableSessionUriSet, CancellationToken cancellationToken, SemaphoreSlim statsGate)
        {
            Tracer.Write($"YoutubeVideoUploadService.Upload: Start with upload: {upload.FilePath}, maxUploadInBytesPerSecond: {YoutubeVideoUploadService.maxUploadInBytesPerSecond}.");

            upload.ClearUploadErrors();

            if (!File.Exists(upload.FilePath))
            {
                Tracer.Write($"YoutubeVideoUploadService.Upload: End, file doesn't exist.");

                upload.AddStatusInformation(StatusInformationCreator.Create("ERR0020", "File does not exist."));
                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                return UploadResult.FailedWithoutDataSent;
            }

            //baseline for the stopped/failed-with-data classification; declared
            //before the try so the cancellation handling in the outer catch can
            //use it even when cancellation happens during initialization (C-1)
            long initialUploadBytesSent = upload.BytesSent;

            try
            {
                Tracer.Write($"YoutubeVideoUploadService.Upload: Initialize upload.");
                ResumeCheckResult resumeCheck = await YoutubeVideoUploadService.initializeUploadAsync(upload, resumableSessionUriSet, cancellationToken, statsGate).ConfigureAwait(false);
                if (resumeCheck == ResumeCheckResult.Stopped)
                {
                    //cancellation during initialization must stop the whole
                    //session as Stopped, never mark the upload (and, via the
                    //caller loop, the rest of the queue) as Failed (C-1)
                    Tracer.Write($"YoutubeVideoUploadService.Upload: End, stopped during initialization.");
                    return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
                }

                if (resumeCheck == ResumeCheckResult.Failed)
                {
                    return UploadResult.FailedWithoutDataSent;
                }

                if (resumeCheck == ResumeCheckResult.Completed)
                {
                    //the server already received the whole file (BUG-05), finish without sending the data again
                    Tracer.Write($"YoutubeVideoUploadService.Upload: End, upload was already completed on the server, video id {upload.VideoId}.");
                    await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Finished, statsGate).ConfigureAwait(false);
                    JsonSerializationContent.JsonSerializer.SerializeAllUploads();
                    return UploadResult.Finished;
                }

                initialUploadBytesSent = upload.BytesSent;
                long lastResumePositionBeforeError = upload.BytesSent;

                JsonSerializationContent.JsonSerializer.SerializeAllUploads();
                Tracer.Write($"YoutubeVideoUploadService.Upload: Initial resume position: {upload.BytesSent}.");

                YoutubeVideoUploadService.setStream(new ThrottledBufferedStream(upload.FilePath, upload.BytesSent, YoutubeVideoUploadService.maxUploadInBytesPerSecond));
                try
                {
                    long fileLength = upload.FileLength;
                    
                    //on IOExceptions try 2 times more to upload the chunk.
                    //no response from the server shall be requested on IOException.
                    short uploadTry = 1;
                    bool error = false;

                    Tracer.Write($"YoutubeVideoUploadService.Upload: fileLength: {fileLength}.");

                    do
                    {
                        if (error)
                        {
                            if (uploadTry > 3)
                            {
                                Tracer.Write($"YoutubeVideoUploadService.Upload: End, Upload not successful after 3 tries for resume position {lastResumePositionBeforeError}.");

                                upload.AddStatusInformation(StatusInformationCreator.Create("ERR0021", $"Upload not successful after 3 tries for resume position {lastResumePositionBeforeError}."));
                                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);

                                YoutubeVideoUploadService.clearStream();
                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, false);
                            }

                            error = false;

                            //give a little time on IOException, e.g. to await router redial in on 24h disconnect
                            await Task.Delay(TimeSpan.FromSeconds(5), cancellationToken).ConfigureAwait(false);

                            Tracer.Write($"YoutubeVideoUploadService.Upload: Getting range due to upload retry.");
                            ResumeCheckResult retryCheck = await YoutubeVideoUploadService.getResumePositionAsync(upload, cancellationToken, statsGate).ConfigureAwait(false);
                            if (retryCheck == ResumeCheckResult.Stopped)
                            {
                                YoutubeVideoUploadService.clearStream();
                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
                            }

                            if (retryCheck == ResumeCheckResult.Failed)
                            {
                                YoutubeVideoUploadService.clearStream();
                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, false);
                            }

                            if (retryCheck == ResumeCheckResult.Completed)
                            {
                                //the server already received the whole file (BUG-05), finish without sending the data again
                                Tracer.Write($"YoutubeVideoUploadService.Upload: End, upload was already completed on the server, video id {upload.VideoId}.");
                                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Finished, statsGate).ConfigureAwait(false);

                                YoutubeVideoUploadService.clearStream();
                                return UploadResult.Finished;
                            }

                            //HttpClient disposed inputStream...
                            YoutubeVideoUploadService.setStream(new ThrottledBufferedStream(upload.FilePath, upload.BytesSent, YoutubeVideoUploadService.maxUploadInBytesPerSecond));

                            Tracer.Write($"YoutubeVideoUploadService.Upload: Upload retry resume postion: {upload.BytesSent}.");

                            if (upload.BytesSent != lastResumePositionBeforeError)
                            {
                                uploadTry = 1;
                                lastResumePositionBeforeError = upload.BytesSent;
                            }

                            upload.AddStatusInformation(StatusInformationCreator.Create("INF0017", $"Resumed upload on position {upload.BytesSent.ToString("N0")} try {uploadTry}."));
                        }

                        Tracer.Write($"YoutubeVideoUploadService.Upload: Upload try: resume position {upload.BytesSent.ToString("N0")} Try {uploadTry}.");
                        Tracer.Write($"YoutubeVideoUploadService.Upload: Creating content.");

                        //when the server already has all bytes, a ranged PUT would produce an invalid
                        //Content-Range (start after end), so only the finalizing status query is sent (BUG-05)
                        bool finalizing = upload.BytesSent >= fileLength;
                        using (StreamContent streamContent = finalizing
                            ? HttpHelper.GetStreamContentContentRangeOnly(fileLength)
                            : HttpHelper.GetStreamContentResumableUpload(YoutubeVideoUploadService.stream, YoutubeVideoUploadService.stream.Length, upload.BytesSent, MimeTypesMap.GetMimeType(upload.FilePath)))
                        {
                            try
                            {
                                using (HttpRequestMessage requestMessage = await HttpHelper.GetAuthenticatedRequestMessageAsync(upload.YoutubeAccount, HttpMethod.Put, upload.ResumableSessionUri, cancellationToken).ConfigureAwait(false))
                                {
                                    
                                    requestMessage.Content = streamContent;
                                    Tracer.Write($"YoutubeVideoUploadService.Upload: Start uploading.");
                                    using (HttpResponseMessage responseMessage = await HttpHelper.UploadClient.SendAsync(requestMessage, cancellationToken).ConfigureAwait(false))
                                    using (responseMessage.Content)
                                    {
                                        Tracer.Write("YoutubeVideoUploadService.Upload: Uploading finished.");
                                        Tracer.Write("YoutubeVideoUploadService.Upload: Reading answer.");
                                        string content = await responseMessage.Content.ReadAsStringAsync().ConfigureAwait(false);
                                        Tracer.Write("YoutubeVideoUploadService.Upload: Reading answer finished.");

                                        if (!responseMessage.IsSuccessStatusCode)
                                        {
                                            throw new HttpStatusException(responseMessage.ReasonPhrase, (int)responseMessage.StatusCode, content);
                                        }
                                  
                                        YoutubeVideoPostResponse response = JsonConvert.DeserializeObject<YoutubeVideoPostResponse>(content);
                                        if (response == null || string.IsNullOrWhiteSpace(response.Id))
                                        {
                                            //a successful PUT without a readable video id
                                            //leaves the session state unknown: the upload
                                            //may already be complete on the server, so
                                            //resolve it with a resume check instead of
                                            //treating it as a send failure and putting
                                            //the data again (BUG-17)
                                            Tracer.Write($"YoutubeVideoUploadService.Upload: Upload response without a video id, checking the session state.");
                                            ResumeCheckResult stateCheck = await YoutubeVideoUploadService.getResumePositionAsync(upload, cancellationToken, statsGate).ConfigureAwait(false);
                                            if (stateCheck == ResumeCheckResult.Completed)
                                            {
                                                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Finished, statsGate).ConfigureAwait(false);

                                                YoutubeVideoUploadService.clearStream();
                                                return UploadResult.Finished;
                                            }

                                            if (stateCheck == ResumeCheckResult.Stopped)
                                            {
                                                YoutubeVideoUploadService.clearStream();
                                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
                                            }

                                            if (stateCheck == ResumeCheckResult.Failed)
                                            {
                                                YoutubeVideoUploadService.clearStream();
                                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, false);
                                            }

                                            upload.AddStatusInformation(StatusInformationCreator.Create("ERR0027", $"Upload response contained no video id, resume position {upload.BytesSent.ToString("N0")} try {uploadTry}."));
                                            error = true;
                                            uploadTry++;
                                            continue;
                                        }

                                        upload.VideoId = response.Id;

                                        //last stats update to reach 0 bytes and time left.
                                        if (!finalizing)
                                        {
                                            upload.BytesSent = YoutubeVideoUploadService.stream.Position;
                                        }

                                        await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Finished, statsGate).ConfigureAwait(false);
                                        Tracer.Write($"YoutubeVideoUploadService.Upload: Upload finished with resume position {lastResumePositionBeforeError}, package size {YoutubeVideoUploadService.stream.ReadBuffer}, video id {upload.VideoId}.");

                                        if (!finalizing && YoutubeVideoUploadService.stream.ReadBuffer != Settings.Instance.UserSettings.NetworkPackageSizeInBytes)
                                        {
                                            Tracer.Write($"YoutubeVideoUploadService.Upload: Real network package size different from configured package size, saving NetworkPackageSizeInBytes, before: {Settings.Instance.UserSettings.NetworkPackageSizeInBytes}, after: {YoutubeVideoUploadService.stream.ReadBuffer}.");
                                            //todo: maybe check/reset max upload after change
                                            Settings.Instance.UserSettings.NetworkPackageSizeInBytes = YoutubeVideoUploadService.stream.ReadBuffer;
                                            JsonSerializationSettings.JsonSerializer.SerializeSettings();
                                        }
                                    }
                                }
                            }
                            catch (TaskCanceledException e)
                            {
                                //an explicit stop wins over the timeout classification (C-1)
                                if (!cancellationToken.IsCancellationRequested && e.InnerException is TimeoutException)
                                {
                                    Tracer.Write($"YoutubeVideoUploadService.Upload: resume position {lastResumePositionBeforeError} try {uploadTry} upload timeout, current position {upload.BytesSent}.");
                                    upload.AddStatusInformation(StatusInformationCreator.Create("ERR0021", $"Timeout on upload resume position {lastResumePositionBeforeError} try {uploadTry}, current position {upload.BytesSent}."));
                                    error = true;
                                    uploadTry++;
                                    continue;
                                }
                                else
                                {
                                    Tracer.Write($"YoutubeVideoUploadService.Upload: End, Upload stopped by user.");

                                    upload.BytesSent = YoutubeVideoUploadService.stream.Position;
                                    await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Stopped, statsGate).ConfigureAwait(false);

                                    YoutubeVideoUploadService.clearStream();
                                    return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
                                }
                            }
                            catch (AuthenticationException e)
                            {
                                Tracer.Write($"YoutubeVideoUploadService.Upload: Authentication exception: {e.ToString()}.");

                                StatusInformation statusInformation = StatusInformationCreatorYoutube.Create("ERR0023", $"Could not upload.", e);
                                upload.AddStatusInformation(statusInformation);

                                error = true;
                                uploadTry++;
                            }
                            catch (HttpStatusException e)
                            {
                                Tracer.Write($"YoutubeVideoUploadService.Upload: HttpResponseMessage unexpected status code resume position {lastResumePositionBeforeError} try {uploadTry}, current position {upload.BytesSent}: {e.StatusCode} {e.Message} with content {e.Content}.");
                                StatusInformation statusInformation = StatusInformationCreatorYoutube.Create("ERR0024", $"Upload failed with resume position {lastResumePositionBeforeError} try {uploadTry}, current position {upload.BytesSent}.", e);

                                upload.AddStatusInformation(statusInformation);
                                if (statusInformation.IsQuotaError)
                                {
                                    Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: End, quota exceeded.");
                                    await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                                    return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, false);
                                }

                                error = true;
                                uploadTry++;
                            }
                            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                            {
                                //cancellation raised outside the send itself (e.g. in a
                                //nested resume check) is a stop, not a send failure (C-1)
                                Tracer.Write($"YoutubeVideoUploadService.Upload: End, Upload stopped by user (OperationCanceledException).");

                                ThrottledBufferedStream currentStream = YoutubeVideoUploadService.stream;
                                if (currentStream != null)
                                {
                                    upload.BytesSent = currentStream.Position;
                                }

                                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Stopped, statsGate).ConfigureAwait(false);

                                YoutubeVideoUploadService.clearStream();
                                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
                            }
                            catch (Exception e)
                            {
                                Tracer.Write($"YoutubeVideoUploadService.Upload: HttpClient.SendAsync Exception resume position {lastResumePositionBeforeError.ToString("N0")} try {uploadTry}: {e.ToString()}.");
                                upload.AddStatusInformation(StatusInformationCreator.Create("ERR0027", $"Upload failed with resume position {lastResumePositionBeforeError.ToString("N0")} try {uploadTry}, current position {upload.BytesSent.ToString("N0")}.", e));
                                
                                error = true;
                                uploadTry++;
                            }
                        }
                    }
                    while(error);
                }
                finally
                {
                    YoutubeVideoUploadService.clearStream();
                }
            }
            catch (OperationCanceledException e) when (cancellationToken.IsCancellationRequested)
            {
                //cancellation anywhere outside the inner PUT handling (retry
                //delays, nested resume checks, token fetch) is a stop; marking
                //the upload Failed here would poison the rest of the queue (C-1)
                Tracer.Write($"YoutubeVideoUploadService.Upload: End, stopped by user: {e.ToString()}.");

                ThrottledBufferedStream currentStream = YoutubeVideoUploadService.stream;
                if (currentStream != null)
                {
                    upload.BytesSent = currentStream.Position;
                }

                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Stopped, statsGate).ConfigureAwait(false);

                YoutubeVideoUploadService.clearStream();
                return YoutubeVideoUploadService.getResult(upload.BytesSent, initialUploadBytesSent, true);
            }
            catch (Exception e)
            {
                Tracer.Write($"YoutubeVideoUploadService.Upload: End, Unexpected Exception: {e.ToString()}.");

                upload.AddStatusInformation(StatusInformationCreator.Create("ERR0028", "Upload failed.", e));
                
                await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);

                YoutubeVideoUploadService.clearStream();
                return UploadResult.FailedWithoutDataSent;
            }

            Tracer.Write($"YoutubeVideoUploadService.Upload: End.");
            return UploadResult.Finished;
        }

        //Sets the upload status while holding the stats gate, so UploadStats.Update
        //never observes a half-finished status transition. This replaces the
        //AutoResetEvent WaitOne calls (BUG-09, see BUG-06): the gate is always
        //released again, and only the in-memory stats computation can hold it,
        //so waiting here is bounded and needs no cancellation token.
        private static async Task setUploadStatusAsync(Upload upload, UplStatus status, SemaphoreSlim statsGate)
        {
            await statsGate.WaitAsync().ConfigureAwait(false);
            try
            {
                upload.UploadStatus = status;
            }
            finally
            {
                statsGate.Release();
            }
        }

        //Marks the upload Stopped (never Failed) after a user cancellation and
        //reports ResumeCheckResult.Stopped to the caller, so a stop during the
        //resume check or session initialization cannot fail the whole queue (C-1)
        private static async Task<ResumeCheckResult> stoppedAsync(Upload upload, SemaphoreSlim statsGate)
        {
            await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Stopped, statsGate).ConfigureAwait(false);
            return ResumeCheckResult.Stopped;
        }

        private static UploadResult getResult(long uploadBytesSent, long initialUploadByteSent, bool stopped)
        {
            if (uploadBytesSent - initialUploadByteSent > 1024 * 1024)
            {
                if (stopped)
                {
                    return UploadResult.StoppedWithDataSent;
                }
                
                return UploadResult.FailedWithDataSent;
            }

            if (stopped)
            {
                return UploadResult.StoppedWithoutDataSent;
            }

            return UploadResult.FailedWithoutDataSent;
        }

        private static async Task<ResumeCheckResult> initializeUploadAsync(Upload upload, Action<Upload> resumableSessionUriSet, CancellationToken cancellationToken, SemaphoreSlim statsGate)
        {
            Tracer.Write($"YoutubeVideoUploadService.initializeUpload: Start.");

            if (string.IsNullOrWhiteSpace(upload.ResumableSessionUri))
            {
                Tracer.Write($"YoutubeVideoUploadService.initializeUploadAsync: Requesting new upload/new resumable session uri.");
                ResumeCheckResult newUploadResult = await YoutubeVideoUploadService.requestNewUploadAsync(upload, cancellationToken, statsGate).ConfigureAwait(false);
                if (newUploadResult == ResumeCheckResult.Stopped)
                {
                    return ResumeCheckResult.Stopped;
                }

                if (newUploadResult == ResumeCheckResult.Failed)
                {
                    return ResumeCheckResult.Failed;
                }

                resumableSessionUriSet(upload);
            }
            else
            {
                Tracer.Write($"YoutubeVideoUploadService.initializeUploadAsync: Continue upload, getting range.");

                ResumeCheckResult resumeCheck = await YoutubeVideoUploadService.getResumePositionAsync(upload, cancellationToken, statsGate).ConfigureAwait(false);
                if (resumeCheck == ResumeCheckResult.Stopped)
                {
                    return ResumeCheckResult.Stopped;
                }

                if (resumeCheck == ResumeCheckResult.Failed)
                {
                    return ResumeCheckResult.Failed;
                }

                if (resumeCheck == ResumeCheckResult.Completed)
                {
                    return ResumeCheckResult.Completed;
                }
            }

            Tracer.Write($"YoutubeVideoUploadService.initializeUpload: End.");
            return ResumeCheckResult.Resume;
        }

        private static async Task<ResumeCheckResult> getResumePositionAsync(Upload upload, CancellationToken cancellationToken, SemaphoreSlim statsGate)
        {
            Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Start");

            StringBuilder errors = new StringBuilder();
            short requestTry = 1;
            bool error = false;

            do
            {
                if (error)
                {
                    if (requestTry > 3)
                    {
                        Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: End, failed 3 times."); ;
                        upload.AddStatusInformation(StatusInformationCreator.Create("ERR0022", $"Getting resume position failed 3 times. Errors: {errors.ToString()}."));
                        await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                        return ResumeCheckResult.Failed;
                    }

                    error = false;

                    //give a little time on IOException, e.g. to await router redial in on 24h disconnect
                    try
                    {
                        await Task.Delay(TimeSpan.FromSeconds(5), cancellationToken).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                    {
                        return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                    }
                }

                if (cancellationToken.IsCancellationRequested)
                {
                    return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                }

                try
                {
                    Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Requesting resume position, try {requestTry}.");
                    long fileLength = new FileInfo(upload.FilePath).Length;
                    using (StreamContent streamContent = HttpHelper.GetStreamContentContentRangeOnly(fileLength))
                    using (HttpRequestMessage requestMessage = await HttpHelper.GetAuthenticatedRequestMessageAsync(
                        upload.YoutubeAccount, HttpMethod.Put, upload.ResumableSessionUri, cancellationToken).ConfigureAwait(false))
                    {
                        requestMessage.Content = streamContent;
                        using (HttpResponseMessage responseMessage = await HttpHelper.StandardClient.SendAsync(requestMessage, cancellationToken).ConfigureAwait(false))
                        using (responseMessage.Content)
                        {
                            string content = await responseMessage.Content.ReadAsStringAsync().ConfigureAwait(false);

                            string range = null;
                            IEnumerable<string> rangeValues;
                            if (responseMessage.Headers.TryGetValues("Range", out rangeValues))
                            {
                                range = rangeValues.FirstOrDefault();
                            }

                            long bytesSent;
                            string videoId;
                            ResumeCheckResult resumeCheck = ResumePositionEvaluator.Evaluate(responseMessage.StatusCode, range, content, fileLength, out bytesSent, out videoId);
                            if (resumeCheck == ResumeCheckResult.Completed)
                            {
                                //200/201: the server already received the whole file (BUG-05)
                                Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Upload already completed on the server, video id {videoId}.");
                                upload.BytesSent = bytesSent;
                                upload.VideoId = videoId;
                                return ResumeCheckResult.Completed;
                            }

                            if (resumeCheck == ResumeCheckResult.Resume)
                            {
                                Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Read header.");

                                if (range == null)
                                {
                                    Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Range header not found, restarting upload.");
                                    errors.AppendLine($"Youtube delivers no resume position information, restarting upload from beginning.");
                                }

                                upload.BytesSent = bytesSent;
                                return ResumeCheckResult.Resume;
                            }

                            throw new HttpStatusException(responseMessage.ReasonPhrase, (int)responseMessage.StatusCode, content);
                        }
                    }
                }
                catch (AuthenticationException e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Authentication exception: {e.ToString()}.");

                    StatusInformationType statusInformationType = StatusInformationType.AuthenticationError;
                    if (e.IsApiResponseError)
                    {
                        statusInformationType |= StatusInformationType.AuthenticationApiResponseError;
                    }

                    StatusInformation statusInformation = StatusInformationCreatorYoutube.Create("ERR0025", $"Could not get resume position.", e);
                    upload.AddStatusInformation(statusInformation);

                    error = true;
                    requestTry++;
                }
                catch (HttpStatusException e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: HttpResponseMessage unexpected status code: {e.StatusCode} {e.Message} with content '{e.Content}'.");
                    StatusInformation statusInformation = StatusInformationCreatorYoutube.Create("ERR0026", "Could not get resume position.", e);
                    upload.AddStatusInformation(statusInformation);
                    if (statusInformation.IsQuotaError)
                    {
                        await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                        Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: End, quota exceeded.");
                        return ResumeCheckResult.Failed;
                    }

                    error = true;
                    requestTry++;
                }
                catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                {
                    return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                }
                catch (Exception e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.getResumePositionAsync: Exception: {e.ToString()}.");
                    errors.AppendLine($"YoutubeVideoUploadService.getResumePositionAsync: Getting upload index failed: {e.Message}.");

                    error = true;
                    requestTry++;
                }
            }
            while (error);

            return ResumeCheckResult.Resume;
        }

        //Returns Resume instead of a bool so a user cancellation during session
        //initialization is reported as Stopped, not Failed (C-1)
        private static async Task<ResumeCheckResult> requestNewUploadAsync(Upload upload, CancellationToken cancellationToken, SemaphoreSlim statsGate)
        {
            Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: Start.");
            YoutubeVideoPostRequest video = new YoutubeVideoPostRequest();

            video.Snippet = new YoutubeVideoPostRequestSnippet();
            video.Snippet.Title = upload.Title;
            video.Snippet.Description = upload.Description;
            video.Snippet.Tags = upload.Tags != null ? upload.Tags.ToArray() : new List<string>().ToArray();
            video.Snippet.VideoLanguage = upload.VideoLanguage != null ? upload.VideoLanguage.Name.Replace('-', '_') : null; //works better with _, with - e.g. German (Switzerland) is not set at all, with _ it is set as German.
            video.Snippet.DescriptionLanguage = upload.DescriptionLanguage != null ? upload.DescriptionLanguage.Name.Replace('-', '_') : null; //works better with _, with - e.g. German (Switzerland) is not set at all, with _ it is set as German.
            video.Snippet.Category = null;
            if (upload.Category != null)
            {
                video.Snippet.Category = upload.Category.Id;
            }


            video.Status = new YoutubeVideoPostRequestStatus();
            video.Status.Privacy = upload.Visibility.ToString().ToLower(); // "unlisted", "private" or "public"

            if (upload.PublishAt != null)
            {
                video.Status.PublishAt = upload.PublishAt.Value.ToString("yyyy-MM-ddTHH:mm:ss.ffffzzz");
            }

            string contentJson = JsonConvert.SerializeObject(video);

            Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: New upload/new resumable session uri request content: {contentJson}.");

            FileInfo fileInfo = new FileInfo(upload.FilePath);
            //request upload session/uri

            //slug header adds original video file name to youtube studio, lambda filters to valid chars (ascii >=32 and <=255)
            string httpHeaderCompatibleString = new String(Path.GetFileName(upload.FilePath).Select(c =>
            {
                if ((c >= ' ' && c <= '~') || c == '\t')
                {
                    return c;
                }

                return '_';
            }).ToArray());

            short requestTry = 1;
            bool error = false;

            do
            {
                if (error)
                {
                    if (requestTry > 3)
                    {
                        Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: End, failed 3 times.");
                        upload.AddStatusInformation(StatusInformationCreator.Create("ERR0029", "Requesting new upload failed 3 times."));
                        await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                        return ResumeCheckResult.Failed;
                    }

                    error = false;

                    //give a little time on IOException, e.g. to await router redial in on 24h disconnect
                    try
                    {
                        await Task.Delay(TimeSpan.FromSeconds(5), cancellationToken).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                    {
                        return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                    }
                }

                if (cancellationToken.IsCancellationRequested)
                {
                    return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                }

                try
                {
                    Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: Requesting new upload.");
                    using (ByteArrayContent byteArrayContent = HttpHelper.GetStreamContent(contentJson, "application/json"))
                    using (HttpRequestMessage requestMessage = await HttpHelper.GetAuthenticatedRequestMessageAsync(
                        upload.YoutubeAccount, HttpMethod.Post, $"{YoutubeVideoUploadService.videoUploadEndpoint}?part=snippet,status&uploadType=resumable", cancellationToken).ConfigureAwait(false))
                    {
                        byteArrayContent.Headers.Add("Slug", httpHeaderCompatibleString);
                        byteArrayContent.Headers.Add("X-Upload-Content-Length", fileInfo.Length.ToString());
                        byteArrayContent.Headers.Add("X-Upload-Content-Type", MimeTypesMap.GetMimeType(upload.FilePath));
                        requestMessage.Content = byteArrayContent;

                        using (HttpResponseMessage responseMessage = await HttpHelper.StandardClient.SendAsync(requestMessage, cancellationToken).ConfigureAwait(false))
                        {
                            string content = await responseMessage.Content.ReadAsStringAsync().ConfigureAwait(false);
                            if (!responseMessage.IsSuccessStatusCode)
                            {
                                throw new HttpStatusException(responseMessage.ReasonPhrase, (int)responseMessage.StatusCode, content);
                            }

                            Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: Read header.");
                            upload.ResumableSessionUri = responseMessage.Headers.GetValues("Location").First();
                            Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: End.");
                        }
                    }
                }
                catch (AuthenticationException e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: Authentication exception: {e.ToString()}.");
                    upload.AddStatusInformation(StatusInformationCreatorYoutube.Create("ERR0030", "Could not request new upload.", e));

                    error = true;
                    requestTry++;
                }
                catch (HttpStatusException e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: HttpResponseMessage unexpected status code: {e.StatusCode} {e.Message} with content '{e.Content}'.");
                    StatusInformation statusInformation = StatusInformationCreatorYoutube.Create("ERR0031", "Could not request new upload.", e);
                    upload.AddStatusInformation(statusInformation);
                    if (statusInformation.IsQuotaError)
                    {
                        await YoutubeVideoUploadService.setUploadStatusAsync(upload, UplStatus.Failed, statsGate).ConfigureAwait(false);
                        Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: End, quota exceeded.");
                        return ResumeCheckResult.Failed;
                    }

                    error = true;
                    requestTry++;
                }
                catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                {
                    return await YoutubeVideoUploadService.stoppedAsync(upload, statsGate).ConfigureAwait(false);
                }
                catch (Exception e)
                {
                    Tracer.Write($"YoutubeVideoUploadService.requestNewUpload: Exception: {e.ToString()}.");
                    upload.AddStatusInformation(StatusInformationCreator.Create("ERR0032", "Could not request new upload.", e));

                    error = true;
                    requestTry++;
                }

            } while (error);

            return ResumeCheckResult.Resume;
        }
    }
}

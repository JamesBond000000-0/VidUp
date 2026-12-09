using System;
using System.Collections.Generic;
using System.IO;
using System.Threading;
using Drexel.VidUp.Business;
using Drexel.VidUp.Utils;
using Newtonsoft.Json;
using Newtonsoft.Json.Converters;

namespace Drexel.VidUp.Json.Content
{
    public class JsonSerializationContent
    {
        private string playlistListFilePath;
        private string uploadListFilePath;
        private string templateListFilePath;
        private string allUploadsFilePath;
        private string youtubeAccountListFilePath;
        private string uploadProgressFilePath;

        private UploadList uploadList;
        private TemplateList templateList;
        private PlaylistList playlistList;
        private YoutubeAccountList youtubeAccountList;

        //serialiazer can also be called on upload thread or file system watcher event e.g.
        //The per-file locks only exclude concurrent writers to the same file
        //(the atomic writer uses a fixed ".tmp" name). They do NOT exclude
        //domain mutations (add/delete/edit on the UI thread), so serialization
        //runs on a snapshot / is retried when the live graph changes under it
        //instead of throwing "Collection was modified" at the caller (H-3).
        private object allUploadsLock = new object();
        private object uploadListLock = new object();
        private object templateListLock = new object();
        private object playlistListLock = new object();
        private object youtubeAccountListLock = new object();
        private object uploadProgressLock = new object();

        private bool serializationEnabled = true;
        private object serializationEnabledLock = new object();
        private int openWritesCount = 0;
        private CountdownEvent openWritesCountDown;

        //Debounced/coalesced saves for edit-driven callers (P-4): view-model
        //setters fire per edited property, and each one used to rewrite the
        //whole uploads/template file synchronously on the UI thread. Scheduling
        //collapses a burst of edits into one write 250 ms after the last one.
        //Upload-thread and discrete-action callers keep using the synchronous
        //Serialize* methods. Pending saves are flushed on shutdown/Close.
        private const int debounceMilliseconds = 250;
        private readonly object debounceLock = new object();
        private Timer allUploadsDebounceTimer;
        private Timer templateListDebounceTimer;
        private int allUploadsSavePending;
        private int templateListSavePending;

        public static JsonSerializationContent JsonSerializer;

        public JsonSerializationContent(string serializationFolder, UploadList uploadList, TemplateList templateList, PlaylistList playlistList, YoutubeAccountList youtubeAccountList)
        {
            this.playlistListFilePath = Path.Combine(serializationFolder, "playlistlist.json");
            this.uploadListFilePath = Path.Combine(serializationFolder, "uploadlist.json");
            this.templateListFilePath = Path.Combine(serializationFolder, "templatelist.json");
            this.allUploadsFilePath = Path.Combine(serializationFolder, "uploads.json");
            this.youtubeAccountListFilePath = Path.Combine(serializationFolder, "accountlist.json");
            this.uploadProgressFilePath = Path.Combine(serializationFolder, "uploadprogress.json");

            this.uploadList = uploadList;
            this.templateList = templateList;
            this.playlistList = playlistList;
            this.youtubeAccountList = youtubeAccountList;
        }

        //Registers an open write so StopSerialization can wait for it. The counter
        //must always be decremented again via EndWrite, even on exceptions (BUG-01),
        //therefore every Serialize method calls EndWrite in a finally block.
        private bool BeginWrite()
        {
            lock(this.serializationEnabledLock)
            {
                if(!this.serializationEnabled)
                {
                    return false;
                }

                this.openWritesCount++;
                return true;
            }
        }

        private void EndWrite()
        {
            lock (this.serializationEnabledLock)
            {
                this.openWritesCount--;
                if (this.openWritesCountDown != null && this.openWritesCountDown.CurrentCount > 0)
                {
                    this.openWritesCountDown.Signal();
                }
            }
        }

        //Serializes the (possibly live) object graph to a string, retrying when
        //a concurrent edit modifies a collection during enumeration (H-3).
        //Edits are short-lived, so a fresh attempt usually succeeds; manifestly
        //invalid state still surfaces after the last attempt. The serializer is
        //created per attempt because a failed Serialize may leave it unusable.
        private static string serializeWithRetry(Func<JsonSerializer> serializerFactory, object value, string description)
        {
            const int maxAttempts = 5;
            for (int attempt = 1; ; attempt++)
            {
                try
                {
                    JsonSerializer serializer = serializerFactory();
                    using (StringWriter stringWriter = new StringWriter())
                    using (JsonWriter writer = new JsonTextWriter(stringWriter))
                    {
                        writer.Formatting = Formatting.Indented;
                        serializer.Serialize(writer, value);
                        writer.Flush();
                        return stringWriter.ToString();
                    }
                }
                catch (InvalidOperationException e) when (attempt < maxAttempts)
                {
                    Tracer.Write($"JsonSerializationContent.serializeWithRetry: {description} changed during serialization (attempt {attempt}/{maxAttempts}: {e.Message}), retrying.");
                    Thread.Sleep(20);
                }
            }
        }

        //Builds the all-uploads snapshot, retrying while a concurrent mutation
        //invalidates the enumeration of the live lists (H-3). Dedup uses a hash
        //set instead of the previous O(N^2) List.Contains scan.
        private List<Upload> snapshotAllUploadsWithRetry()
        {
            const int maxAttempts = 5;
            for (int attempt = 1; ; attempt++)
            {
                try
                {
                    HashSet<Upload> seen = new HashSet<Upload>();
                    List<Upload> allUploads = new List<Upload>();

                    foreach (Upload upload in this.uploadList)
                    {
                        if (seen.Add(upload))
                        {
                            allUploads.Add(upload);
                        }
                    }

                    foreach (Template template in this.templateList)
                    {
                        foreach (Upload upload in template.Uploads)
                        {
                            if (seen.Add(upload))
                            {
                                allUploads.Add(upload);
                            }
                        }
                    }

                    return allUploads;
                }
                catch (InvalidOperationException e) when (attempt < maxAttempts)
                {
                    Tracer.Write($"JsonSerializationContent.snapshotAllUploadsWithRetry: upload lists changed during snapshot (attempt {attempt}/{maxAttempts}: {e.Message}), retrying.");
                    Thread.Sleep(20);
                }
            }
        }

        private static JsonSerializer createAllUploadsSerializer()
        {
            JsonSerializer serializer = new JsonSerializer();
            serializer.Converters.Add(new StringEnumConverter());
            serializer.Converters.Add(new TemplateGuidStringConverter());
            serializer.Converters.Add(new PlaylistPlaylistIdConverter());
            serializer.Converters.Add(new CategoryIdConverter());
            serializer.Converters.Add(new CultureInfoCultureStringConverter());
            serializer.Converters.Add(new YoutubeAccountGuidStringConverter());
            serializer.Formatting = Formatting.Indented;
            return serializer;
        }

        private static JsonSerializer createTemplateListSerializer()
        {
            JsonSerializer serializer = new JsonSerializer();
            serializer.Converters.Add(new StringEnumConverter());
            serializer.Converters.Add(new UploadGuidStringConverter());
            serializer.Converters.Add(new PlaylistPlaylistIdConverter());
            serializer.Converters.Add(new CategoryIdConverter());
            serializer.Converters.Add(new CultureInfoCultureStringConverter());
            serializer.Converters.Add(new YoutubeAccountGuidStringConverter());
            serializer.Formatting = Formatting.Indented;
            return serializer;
        }

        private static JsonSerializer createPlaylistListSerializer()
        {
            JsonSerializer serializer = new JsonSerializer();
            serializer.Converters.Add(new YoutubeAccountGuidStringConverter());
            serializer.Formatting = Formatting.Indented;
            return serializer;
        }

        //on Upload [JsonObject(MemberSerialization = MemberSerialization.OptIn)]
        //is set so only opt-in properties/fields with [JsonProperty] are serialized
        public void SerializeAllUploads()
        {
            Tracer.Write($"JsonSerializationContent.SerializeAllUploads: Start.");

            if(!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializeAllUploads: End, serialization disabled.");
                return;
            }

            try
            {
                //snapshot, serialization and write stay inside the lock (BUG-13:
                //a snapshot taken outside could be overtaken by a newer save's
                //write and then overwrite it with older content when it finally
                //writes). The retry helpers only make this tolerant against
                //concurrent domain mutations, which never take this lock (H-3).
                lock(this.allUploadsLock)
                {
                    List<Upload> allUploads = this.snapshotAllUploadsWithRetry();
                    string content = serializeWithRetry(createAllUploadsSerializer, allUploads, "uploads");
                    AtomicFileWriter.WriteTextAtomic(this.allUploadsFilePath, content);
                }

                Tracer.Write($"JsonSerializationContent.SerializeAllUploads: End.");
            }
            finally
            {
                this.EndWrite();
            }
        }

        //on UploadList [JsonObject(MemberSerialization = MemberSerialization.OptIn)]
        //is set so only opt-in properties/fields with [JsonProperty] are serialized
        //uploadList changes are only triggered by GUI thread, even file system watcher call
        //is invoked on the GUI thread.
        public void SerializeUploadList()
        {
            Tracer.Write($"JsonSerializationContent.SerializeUploadList: Start.");

            if (!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializeUploadList: End, serialization disabled.");
                return;
            }

            try
            {
                lock (this.uploadListLock)
                {
                    string content = serializeWithRetry(() =>
                    {
                        JsonSerializer serializer = new JsonSerializer();
                        serializer.Converters.Add(new UploadGuidStringConverter());
                        serializer.Formatting = Formatting.Indented;
                        return serializer;
                    }, this.uploadList, "upload list");

                    AtomicFileWriter.WriteTextAtomic(this.uploadListFilePath, content);
                }

                Tracer.Write($"JsonSerializationContent.SerializeUploadList: End.");
            }
            finally
            {
                this.EndWrite();
            }
        }

        //on TemplateList [JsonObject(MemberSerialization = MemberSerialization.OptIn)]
        //is set so only opt-in properties/fields with [JsonProperty] are serialized
        public void SerializeTemplateList()
        {
            Tracer.Write($"JsonSerializationContent.SerializeTemplateList: Start.");

            if (!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializeTemplateList: End, serialization disabled.");
                return;
            }

            try
            {
                lock (this.templateListLock)
                {
                    string content = serializeWithRetry(createTemplateListSerializer, this.templateList, "template list");
                    AtomicFileWriter.WriteTextAtomic(this.templateListFilePath, content);
                }

                Tracer.Write($"JsonSerializationContent.SerializeTemplateList: End.");
            }
            finally
            {
                this.EndWrite();
            }
        }

        public void SerializePlaylistList()
        {
            Tracer.Write($"JsonSerializationContent.SerializePlaylistList: Start.");

            if (!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializePlaylistList: End, serialization disabled.");
                return;
            }

            try
            {
                lock (this.playlistListLock)
                {
                    string content = serializeWithRetry(createPlaylistListSerializer, this.playlistList, "playlist list");
                    AtomicFileWriter.WriteTextAtomic(this.playlistListFilePath, content);
                }

                Tracer.Write($"JsonSerializationContent.SerializePlaylistList: End.");
            }
            finally
            {
                this.EndWrite();
            }
        }

        public void SerializeYoutubeAccountList()
        {
            Tracer.Write($"JsonSerializationContent.SerializeYoutubeAccountList: Start.");

            if (!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializeYoutubeAccountList: End, serialization disabled.");
                return;
            }

            try
            {
                lock (this.youtubeAccountListLock)
                {
                    string content = serializeWithRetry(() =>
                    {
                        JsonSerializer serializer = new JsonSerializer();
                        serializer.Formatting = Formatting.Indented;
                        return serializer;
                    }, this.youtubeAccountList, "youtube account list");

                    AtomicFileWriter.WriteTextAtomic(this.youtubeAccountListFilePath, content);
                }

                Tracer.Write($"JsonSerializationContent.SerializeYoutubeAccountList: End.");
            }
            finally
            {
                this.EndWrite();
            }
        }

        public void SerializeUploadProgress(UploadProgress progress)
        {
            Tracer.Write($"JsonSerializationContent.SerializeUploadProgress: Start.", TraceLevel.Detailed);

            if (!this.BeginWrite())
            {
                Tracer.Write($"JsonSerializationContent.SerializeUploadProgress: End, serialization disabled.");
                return;
            }

            try
            {
                JsonSerializer serializer = new JsonSerializer();

                serializer.Formatting = Formatting.Indented;

                lock (this.uploadProgressLock)
                {
                    AtomicFileWriter.WriteJsonAtomic(this.uploadProgressFilePath, serializer, progress);
                }

                Tracer.Write($"JsonSerializationContent.SerializeUploadProgress: End.", TraceLevel.Detailed);
            }
            finally
            {
                this.EndWrite();
            }
        }

        private bool isSerializationEnabled()
        {
            lock (this.serializationEnabledLock)
            {
                return this.serializationEnabled;
            }
        }

        public void ScheduleSerializeAllUploads()
        {
            if (!this.isSerializationEnabled())
            {
                return;
            }

            Interlocked.Exchange(ref this.allUploadsSavePending, 1);
            this.getOrCreateDebounceTimer(ref this.allUploadsDebounceTimer, this.debouncedAllUploadsSave).Change(debounceMilliseconds, Timeout.Infinite);
        }

        public void ScheduleSerializeTemplateList()
        {
            if (!this.isSerializationEnabled())
            {
                return;
            }

            Interlocked.Exchange(ref this.templateListSavePending, 1);
            this.getOrCreateDebounceTimer(ref this.templateListDebounceTimer, this.debouncedTemplateListSave).Change(debounceMilliseconds, Timeout.Infinite);
        }

        private Timer getOrCreateDebounceTimer(ref Timer timer, TimerCallback callback)
        {
            lock (this.debounceLock)
            {
                if (timer == null)
                {
                    timer = new Timer(callback, null, Timeout.Infinite, Timeout.Infinite);
                }

                return timer;
            }
        }

        private void debouncedAllUploadsSave(object state)
        {
            //timer callbacks must never throw (process termination), trace instead
            try
            {
                if (Interlocked.Exchange(ref this.allUploadsSavePending, 0) == 1)
                {
                    this.SerializeAllUploads();
                }
            }
            catch (Exception e)
            {
                Tracer.Write($"JsonSerializationContent.debouncedAllUploadsSave: debounced save failed: {e}");
            }
        }

        private void debouncedTemplateListSave(object state)
        {
            try
            {
                if (Interlocked.Exchange(ref this.templateListSavePending, 0) == 1)
                {
                    this.SerializeTemplateList();
                }
            }
            catch (Exception e)
            {
                Tracer.Write($"JsonSerializationContent.debouncedTemplateListSave: debounced save failed: {e}");
            }
        }

        //Runs any pending debounced saves synchronously. Called on shutdown
        //(StopSerialization) and from the main window's Close so a scheduled
        //save is never lost just because the app/test closed within 250 ms.
        public void FlushPendingSerializations()
        {
            if (Interlocked.Exchange(ref this.allUploadsSavePending, 0) == 1)
            {
                try
                {
                    this.SerializeAllUploads();
                }
                catch (Exception e)
                {
                    Tracer.Write($"JsonSerializationContent.FlushPendingSerializations: all uploads save failed: {e}");
                }
            }

            if (Interlocked.Exchange(ref this.templateListSavePending, 0) == 1)
            {
                try
                {
                    this.SerializeTemplateList();
                }
                catch (Exception e)
                {
                    Tracer.Write($"JsonSerializationContent.FlushPendingSerializations: template list save failed: {e}");
                }
            }
        }

        public CountdownEvent StopSerialization()
        {
            //flush pending debounced saves while serialization is still enabled
            this.FlushPendingSerializations();

            lock (this.debounceLock)
            {
                this.allUploadsDebounceTimer?.Dispose();
                this.allUploadsDebounceTimer = null;
                this.templateListDebounceTimer?.Dispose();
                this.templateListDebounceTimer = null;
            }

            lock (this.serializationEnabledLock)
            {
                this.serializationEnabled = false;
                //create the event only once, so a second call cannot replace the
                //event in-flight writes are signaling on (BUG-01).
                if (this.openWritesCountDown == null)
                {
                    this.openWritesCountDown = new CountdownEvent(this.openWritesCount);
                }
            }

            return this.openWritesCountDown;
        }
    }
}

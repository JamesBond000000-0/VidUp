using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Threading;
using Drexel.VidUp.Business;
using Drexel.VidUp.Json.Content;
using Drexel.VidUp.Json.Settings;
using Drexel.VidUp.Utils;

namespace Drexel.VidUp.JsonHarness
{
    //Phase 1 bidirectional-compatibility harness (Task 10).
    //
    //Usage: VidUp.JsonHarness <dir> --load-only|--write
    //stdout: exactly one JSON line
    //  {"accounts":N,"playlists":N,"templates":N,"uploads":N,"uploadList":N,
    //   "reserialize":{"allUploads":B,"uploadList":B,"templateList":B,
    //                    "playlistList":B,"youtubeAccountList":B},
    //   "backupRecovered":["<file>",...]}
    //exit: 0 = load (and, with --write, re-serialization) succeeded, defaults
    //        and replacement/repair flags included
    //      1 = unexpected exception (details on stderr, nothing on stdout)
    //      2 = bad arguments (usage on stderr)
    //
    //One directory per process: the loaders keep static state
    //(JsonDeserializationContent.AllUploads and the repository statics),
    //so callers must spawn one process per directory.
    public static class Program
    {
        public static int Main(string[] args)
        {
            //Argument validation touches only System.* types. The first
            //VidUp.Business/Json access must be the Settings assignment
            //below: the Cultures static constructor dereferences
            //Settings.Instance.UserSettings, so it would fail (and poison
            //the type) if it ran before Settings.Instance exists.
            if (args == null
                || args.Length != 2
                || !(args[1] == "--load-only" || args[1] == "--write")
                || string.IsNullOrWhiteSpace(args[0])
                || !Directory.Exists(args[0]))
            {
                Console.Error.WriteLine("Usage: VidUp.JsonHarness <dir> --load-only|--write");
                return 2;
            }

            string dir = args[0];
            bool write = args[1] == "--write";

            try
            {
                //Must precede any Business/Json static initialization.
                Settings.Instance = new Settings("", "");

                DeserializationRepositoryContent.ClearRepositories();
                DeserializationRepositorySettings.ClearRepositories();

                ReSerialize reSerialize = new ReSerialize();
                JsonDeserializationContent deserializer = new JsonDeserializationContent(dir, Settings.Instance.ThumbnailFallbackImageFolder);
                deserializer.Deserialize(reSerialize);

                //Copy the repositories out of the statics, then clear them,
                //mirroring MainWindowViewModel.deserializeContent.
                YoutubeAccountList youtubeAccountList = DeserializationRepositoryContent.YoutubeAccountList;
                TemplateList templateList = DeserializationRepositoryContent.TemplateList;
                UploadList uploadList = DeserializationRepositoryContent.UploadList;
                PlaylistList playlistList = DeserializationRepositoryContent.PlaylistList;

                int accounts = youtubeAccountList != null ? youtubeAccountList.AccountCount : 0;
                int playlists = playlistList != null ? playlistList.PlaylistCount : 0;
                int templates = templateList != null ? templateList.TemplateCount : 0;
                int uploadListCount = uploadList != null ? uploadList.UploadCount : 0;

                List<Upload> allUploads = JsonDeserializationContent.AllUploads;
                int uploads = allUploads != null ? allUploads.Count : 0;

                List<string> backupRecovered = new List<string>(deserializer.BackupRecoveredFiles);

                DeserializationRepositoryContent.ClearRepositories();

                if (write)
                {
                    JsonSerializationContent.JsonSerializer = new JsonSerializationContent(dir, uploadList, templateList, playlistList, youtubeAccountList);

                    //Mirrors MainWindowViewModel.reSerialize: same order,
                    //same per-flag condition.
                    if (reSerialize.AllUploads)
                    {
                        JsonSerializationContent.JsonSerializer.SerializeAllUploads();
                    }

                    if (reSerialize.UploadList)
                    {
                        JsonSerializationContent.JsonSerializer.SerializeUploadList();
                    }

                    if (reSerialize.TemplateList)
                    {
                        JsonSerializationContent.JsonSerializer.SerializeTemplateList();
                    }

                    if (reSerialize.PlaylistList)
                    {
                        JsonSerializationContent.JsonSerializer.SerializePlaylistList();
                    }

                    if (reSerialize.YoutubeAccountList)
                    {
                        JsonSerializationContent.JsonSerializer.SerializeYoutubeAccountList();
                    }

                    //Flush + Stop wait, mirroring MainWindow.closed.
                    //StopSerialization flushes pending saves again (idempotent).
                    JsonSerializationContent.JsonSerializer.FlushPendingSerializations();
                    CountdownEvent serializationDone = JsonSerializationContent.JsonSerializer.StopSerialization();
                    if (!serializationDone.Wait(TimeSpan.FromSeconds(10)))
                    {
                        throw new TimeoutException("Timed out waiting for content serialization to finish.");
                    }
                }

                Console.Out.WriteLine(BuildSummaryLine(accounts, playlists, templates, uploads, uploadListCount, reSerialize, backupRecovered));
                return 0;
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine(ex.ToString());
                return 1;
            }
        }

        private static string BuildSummaryLine(int accounts, int playlists, int templates, int uploads, int uploadListCount, ReSerialize reSerialize, List<string> backupRecovered)
        {
            using (MemoryStream stream = new MemoryStream())
            {
                using (Utf8JsonWriter writer = new Utf8JsonWriter(stream))
                {
                    writer.WriteStartObject();
                    writer.WriteNumber("accounts", accounts);
                    writer.WriteNumber("playlists", playlists);
                    writer.WriteNumber("templates", templates);
                    writer.WriteNumber("uploads", uploads);
                    writer.WriteNumber("uploadList", uploadListCount);

                    writer.WriteStartObject("reserialize");
                    writer.WriteBoolean("allUploads", reSerialize.AllUploads);
                    writer.WriteBoolean("uploadList", reSerialize.UploadList);
                    writer.WriteBoolean("templateList", reSerialize.TemplateList);
                    writer.WriteBoolean("playlistList", reSerialize.PlaylistList);
                    writer.WriteBoolean("youtubeAccountList", reSerialize.YoutubeAccountList);
                    writer.WriteEndObject();

                    writer.WriteStartArray("backupRecovered");
                    foreach (string fileName in backupRecovered)
                    {
                        writer.WriteStringValue(fileName);
                    }

                    writer.WriteEndArray();
                    writer.WriteEndObject();
                }

                return Encoding.UTF8.GetString(stream.ToArray());
            }
        }
    }
}

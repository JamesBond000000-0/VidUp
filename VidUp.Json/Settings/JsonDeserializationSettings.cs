using System;
using System.IO;
using System.Reflection;
using Drexel.VidUp.Utils;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace Drexel.VidUp.Json.Settings
{
    public class JsonDeserializationSettings
    {
        private string settingsFilePath;

        public JsonDeserializationSettings(string serializationFolder)
        {
            this.settingsFilePath = Path.Combine(serializationFolder, "settings.json");
        }

        public static string DeserializeFolderSuffix()
        {
            string path = Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "appsettings.json");
            JObject appSettings = JObject.Parse(File.ReadAllText(path));
            return appSettings["FolderSuffix"].Value<string>();
        }



        //Same recovery policy as the content files (BUG-01/H-2): prefer the main
        //file, fall back to its ".bak" backup (written atomically alongside it)
        //when the main file is not even parseable JSON anymore.
        private string getReadFilePath(string filePath)
        {
            if (!File.Exists(filePath) || JsonDeserializationSettings.isValidJson(filePath))
            {
                return filePath;
            }

            string backupFilePath = filePath + ".bak";
            if (File.Exists(backupFilePath) && JsonDeserializationSettings.isValidJson(backupFilePath))
            {
                Tracer.Write($"JsonDeserializationSettings.getReadFilePath: settings.json is unreadable, falling back to backup file settings.json.bak.");
                return backupFilePath;
            }

            return filePath;
        }

        private static bool isValidJson(string filePath)
        {
            try
            {
                using (StreamReader sr = new StreamReader(filePath))
                using (JsonReader reader = new JsonTextReader(sr))
                {
                    JToken.Load(reader);
                }

                return true;
            }
            catch
            {
                return false;
            }
        }

        public void DeserializeSettings()
        {
            if (!File.Exists(this.settingsFilePath))
            {
                DeserializationRepositorySettings.UserSettings = new UserSettings();
                return;
            }

            JsonSerializer serializer = new JsonSerializer();

            try
            {
                using (StreamReader sr = new StreamReader(this.getReadFilePath(this.settingsFilePath)))
                using (JsonReader reader = new JsonTextReader(sr))
                {
                    DeserializationRepositorySettings.UserSettings = serializer.Deserialize<UserSettings>(reader);
                }
            }
            catch (Exception ex)
            {
                //a broken settings.json (and no readable backup) must not abort
                //startup (H-2): continue with default settings and leave the
                //broken file untouched on disk, like the other storage files.
                Tracer.Write($"JsonDeserializationSettings.DeserializeSettings: settings storage file could not be deserialized ({ex.GetType().Name}: {ex.Message}), continuing with default settings.");
                DeserializationRepositorySettings.UserSettings = new UserSettings();
                return;
            }

            if (DeserializationRepositorySettings.UserSettings == null)
            {
                DeserializationRepositorySettings.UserSettings = new UserSettings();
            }
        }
    }
}

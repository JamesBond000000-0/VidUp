using System;
using System.IO;
using Newtonsoft.Json;

namespace Drexel.VidUp.Json.Content
{
    //Writes a JSON file atomically (BUG-01): the content is first written to a
    //temporary file in the same folder and then swapped into place, keeping the
    //previous generation as "<file>.bak" (one generation only). If serialization
    //fails, the existing file stays untouched and no partial file is left behind.
    internal static class AtomicFileWriter
    {
        public static void WriteJsonAtomic(string filePath, JsonSerializer serializer, object value)
        {
            string tempFilePath = filePath + ".tmp";
            try
            {
                using (FileStream fileStream = new FileStream(tempFilePath, FileMode.Create, FileAccess.Write, FileShare.None))
                using (StreamWriter streamWriter = new StreamWriter(fileStream))
                using (JsonWriter writer = new JsonTextWriter(streamWriter))
                {
                    serializer.Serialize(writer, value);
                }

                AtomicFileWriter.replaceTempFile(tempFilePath, filePath);
            }
            catch
            {
                try
                {
                    if (File.Exists(tempFilePath))
                    {
                        File.Delete(tempFilePath);
                    }
                }
                catch
                {
                    //best effort cleanup only, the original exception is the relevant one
                }

                throw;
            }
        }

        //Writes already-serialized content atomically. Serialization itself
        //happens in the caller (with retries while the live object graph is
        //being edited, H-3); callers keep their per-file lock around serialize
        //plus this write to preserve save ordering (BUG-13).
        public static void WriteTextAtomic(string filePath, string content)
        {
            string tempFilePath = filePath + ".tmp";
            try
            {
                File.WriteAllText(tempFilePath, content);
                AtomicFileWriter.replaceTempFile(tempFilePath, filePath);
            }
            catch
            {
                try
                {
                    if (File.Exists(tempFilePath))
                    {
                        File.Delete(tempFilePath);
                    }
                }
                catch
                {
                    //best effort cleanup only, the original exception is the relevant one
                }

                throw;
            }
        }

        private static void replaceTempFile(string tempFilePath, string filePath)
        {
            if (File.Exists(filePath))
            {
                File.Replace(tempFilePath, filePath, filePath + ".bak");
            }
            else
            {
                File.Move(tempFilePath, filePath);
            }
        }
    }
}

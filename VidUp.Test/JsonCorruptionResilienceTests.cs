using System;
using System.IO;
using Drexel.VidUp.Business;
using Drexel.VidUp.Json.Content;
using Drexel.VidUp.Json.Settings;
using NUnit.Framework;

namespace Drexel.VidUp.Test
{
    //H-2: a structurally broken (truncated) or literal-null storage file must
    //not abort startup. Previously only uploads.json had this protection; the
    //other loaders threw straight out of Deserialize().
    [TestFixture]
    public class JsonCorruptionResilienceTests
    {
        private string folder;

        [SetUp]
        public void SetUp()
        {
            this.folder = Path.Combine(Path.GetTempPath(), "vidup-corrupt-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(this.folder);
            DeserializationRepositoryContent.ClearRepositories();
            DeserializationRepositorySettings.ClearRepositories();
        }

        [TearDown]
        public void TearDown()
        {
            DeserializationRepositoryContent.ClearRepositories();
            DeserializationRepositorySettings.ClearRepositories();
            if (Directory.Exists(this.folder))
            {
                Directory.Delete(this.folder, true);
            }
        }

        private void writeCorrupt(string fileName)
        {
            File.WriteAllText(Path.Combine(this.folder, fileName), "{ this is not valid json");
        }

        private void writeNull(string fileName)
        {
            File.WriteAllText(Path.Combine(this.folder, fileName), "null");
        }

        [Test]
        public void Deserialize_TruncatedFiles_DoesNotThrowAndFallsBackToEmpty()
        {
            this.writeCorrupt("accountlist.json");
            this.writeCorrupt("playlistlist.json");
            this.writeCorrupt("templatelist.json");
            this.writeCorrupt("uploads.json");
            this.writeCorrupt("uploadlist.json");

            JsonDeserializationContent content = new JsonDeserializationContent(this.folder, this.folder);
            Assert.DoesNotThrow(() => content.Deserialize(new ReSerialize()));

            Assert.That(DeserializationRepositoryContent.YoutubeAccountList, Is.Not.Null);
            Assert.That(DeserializationRepositoryContent.YoutubeAccountList.AccountCount, Is.GreaterThanOrEqualTo(1), "a default account must be created");
            Assert.That(DeserializationRepositoryContent.PlaylistList, Is.Not.Null);
            Assert.That(DeserializationRepositoryContent.PlaylistList.PlaylistCount, Is.EqualTo(0));
            Assert.That(DeserializationRepositoryContent.TemplateList, Is.Not.Null);
            Assert.That(DeserializationRepositoryContent.TemplateList.TemplateCount, Is.EqualTo(0));
            Assert.That(DeserializationRepositoryContent.UploadList, Is.Not.Null);
            Assert.That(DeserializationRepositoryContent.UploadList.UploadCount, Is.EqualTo(0));
        }

        [Test]
        public void Deserialize_NullLiteralFiles_DoesNotThrowAndFallsBackToEmpty()
        {
            this.writeNull("accountlist.json");
            this.writeNull("playlistlist.json");
            this.writeNull("templatelist.json");
            this.writeNull("uploads.json");
            this.writeNull("uploadlist.json");

            JsonDeserializationContent content = new JsonDeserializationContent(this.folder, this.folder);
            Assert.DoesNotThrow(() => content.Deserialize(new ReSerialize()));

            Assert.That(DeserializationRepositoryContent.YoutubeAccountList, Is.Not.Null);
            Assert.That(DeserializationRepositoryContent.YoutubeAccountList.AccountCount, Is.GreaterThanOrEqualTo(1));
            Assert.That(DeserializationRepositoryContent.PlaylistList.PlaylistCount, Is.EqualTo(0));
            Assert.That(DeserializationRepositoryContent.TemplateList.TemplateCount, Is.EqualTo(0));
            Assert.That(DeserializationRepositoryContent.UploadList.UploadCount, Is.EqualTo(0));
        }

        [Test]
        public void DeserializeSettings_TruncatedFile_DoesNotThrowAndUsesDefaults()
        {
            this.writeCorrupt("settings.json");

            JsonDeserializationSettings settings = new JsonDeserializationSettings(this.folder);
            Assert.DoesNotThrow(() => settings.DeserializeSettings());
            Assert.That(DeserializationRepositorySettings.UserSettings, Is.Not.Null);
        }

        [Test]
        public void DeserializeSettings_CorruptMainFile_RecoversFromBackup()
        {
            this.writeCorrupt("settings.json");
            File.WriteAllText(
                Path.Combine(this.folder, "settings.json.bak"),
                "{\"networkPackageSizeInBytes\": 123456}");

            JsonDeserializationSettings settings = new JsonDeserializationSettings(this.folder);
            Assert.DoesNotThrow(() => settings.DeserializeSettings());
            Assert.That(DeserializationRepositorySettings.UserSettings, Is.Not.Null);
            Assert.That(DeserializationRepositorySettings.UserSettings.NetworkPackageSizeInBytes, Is.EqualTo(123456));
        }
    }
}

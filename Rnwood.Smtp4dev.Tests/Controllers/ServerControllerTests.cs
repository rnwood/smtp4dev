using System;
using System.IO;
using System.Linq;
using System.Text.Json;
using Microsoft.AspNetCore.Http;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Extensions.Options;
using NSubstitute;
using Rnwood.Smtp4dev.Controllers;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Service;
using Xunit;
using AwesomeAssertions;
using CommandLiners;

namespace Rnwood.Smtp4dev.Tests.Controllers
{
    public class ServerControllerTests
    {
        [Fact]
        public void GetServer_WhenSettingsAreLocked_OmitsRelayPassword()
        {
            var serverOptions = Substitute.For<IOptionsMonitor<ServerOptions>>();
            serverOptions.CurrentValue.Returns(new ServerOptions());
            var relayOptions = Substitute.For<IOptionsMonitor<RelayOptions>>();
            relayOptions.CurrentValue.Returns(new RelayOptions { Password = "secret" });
            var desktopOptions = Substitute.For<IOptionsMonitor<DesktopOptions>>();
            desktopOptions.CurrentValue.Returns(new DesktopOptions());
            var hostingEnvironmentHelper = Substitute.For<IHostingEnvironmentHelper>();
            hostingEnvironmentHelper.SettingsAreEditable.Returns(false);

            var controller = new ServerController(
                Substitute.For<ISmtp4devServer>(),
                null,
                null,
                serverOptions,
                relayOptions,
                desktopOptions,
                null,
                new CommandLineOptions(),
                hostingEnvironmentHelper)
            {
                ControllerContext = new ControllerContext
                {
                    HttpContext = new DefaultHttpContext()
                }
            };

            var result = controller.GetServer();
            using JsonDocument json = JsonDocument.Parse(
                JsonSerializer.Serialize(result, new JsonSerializerOptions(JsonSerializerDefaults.Web)));

            Assert.Null(result.RelayPassword);
            Assert.False(json.RootElement.TryGetProperty("relayPassword", out _));
        }

        [Fact]
        public void UpdateRelayPasswordSetting_WhenLocked_PreservesEditablePassword()
        {
            var editableSettings = new RelayOptionsSource { Password = "stored-password" };
            var serverUpdate = new Rnwood.Smtp4dev.ApiModel.Server { RelayPassword = null };

            ServerController.UpdateRelayPasswordSetting(
                editableSettings,
                serverUpdate,
                new RelayOptionsSource(),
                isLocked: true);

            Assert.Equal("stored-password", editableSettings.Password);
        }

        // TODO: Add tests for hostname preservation logic when mocking infrastructure is improved
        // The fix in ServerController.cs line 256 removes the problematic condition that caused
        // hostname to be reset when saving from other tabs.
        //
        // The fix changed this line:
        // FROM: newSettings.HostName = serverUpdate.HostName != defaultSettingsFile.ServerOptions.HostName && serverUpdate.HostName != currentSettings.HostName ? serverUpdate.HostName : null;
        // TO:   newSettings.HostName = serverUpdate.HostName != defaultSettingsFile.ServerOptions.HostName ? serverUpdate.HostName : null;
        //
        // This ensures that hostname is preserved when it differs from the default, regardless of whether
        // it matches the current settings (which it should when the frontend sends the unchanged value).
    }
}
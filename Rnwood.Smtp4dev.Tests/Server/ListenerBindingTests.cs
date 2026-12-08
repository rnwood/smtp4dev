using System;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Pop3;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Tests.TestHelpers;
using Rnwood.SmtpServer;
using Xunit;
using AppServerOptions = Rnwood.Smtp4dev.Server.Settings.ServerOptions;

namespace Rnwood.Smtp4dev.Tests.Server;

public class ListenerBindingTests
{
    [Fact]
    public async Task Listeners_DefaultToLoopback()
    {
        await AssertListenerBindingsAsync(allowRemoteConnections: false, IPAddress.Loopback);
    }

    [Fact]
    public async Task Listeners_AllowRemoteConnections_BindToAllInterfaces()
    {
        await AssertListenerBindingsAsync(allowRemoteConnections: true, IPAddress.Any);
    }

    private static async Task AssertListenerBindingsAsync(bool allowRemoteConnections, IPAddress expectedAddress)
    {
        var options = new AppServerOptions
        {
            Port = GetAvailablePort(),
            ImapPort = GetAvailablePort(),
            Pop3Port = GetAvailablePort(),
            DisableIPv6 = true
        };
        if (allowRemoteConnections)
        {
            options.AllowRemoteConnections = true;
        }

        var optionsMonitor = new TestOptionsMonitor<AppServerOptions>(options);
        var relayOptionsMonitor = new TestOptionsMonitor<RelayOptions>(new RelayOptions());
        var scriptingHost = new ScriptingHost(relayOptionsMonitor, optionsMonitor);

        var services = new ServiceCollection();
        using var serviceProvider = services.BuildServiceProvider();
        using var loggerFactory = LoggerFactory.Create(_ => { });

        using var smtpServer = new SmtpServer(
            Rnwood.SmtpServer.ServerOptions.Builder()
                .WithPort(options.Port)
                .WithAllowRemoteConnections(options.AllowRemoteConnections)
                .WithEnableIpV6(false)
                .Build());
        var imapServer = new ImapServer(optionsMonitor, scriptingHost, serviceProvider.GetRequiredService<IServiceScopeFactory>());
        var pop3Server = new Pop3Server(optionsMonitor, loggerFactory.CreateLogger<Pop3Server>(), serviceProvider.GetRequiredService<IServiceScopeFactory>());

        try
        {
            smtpServer.Start();
            imapServer.TryStart();
            pop3Server.TryStart();

            Assert.Equal(expectedAddress, Assert.Single(smtpServer.ListeningEndpoints).Address);
            await AssertListenerAddressAsync(options.ImapPort.Value, expectedAddress);
            await AssertListenerAddressAsync(options.Pop3Port.Value, expectedAddress);
        }
        finally
        {
            pop3Server.Stop();
            imapServer.Stop();
            smtpServer.Stop();
        }
    }

    private static int GetAvailablePort()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        return ((IPEndPoint)listener.LocalEndpoint).Port;
    }

    private static async Task AssertListenerAddressAsync(int port, IPAddress expectedAddress)
    {
        DateTime deadline = DateTime.UtcNow.AddSeconds(5);
        IPEndPoint[] endpoints;
        do
        {
            endpoints = IPGlobalProperties.GetIPGlobalProperties().GetActiveTcpListeners()
                .Where(endpoint => endpoint.Port == port)
                .ToArray();
            if (endpoints.Length > 0)
            {
                break;
            }

            await Task.Delay(50);
        } while (DateTime.UtcNow < deadline);

        Assert.Equal(expectedAddress, Assert.Single(endpoints).Address);
    }
}

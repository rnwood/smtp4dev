using System;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Tests.TestHelpers;
using Xunit;
using AppServerOptions = Rnwood.Smtp4dev.Server.Settings.ServerOptions;
using Pop3ProtocolServer = Rnwood.Smtp4dev.Server.Pop3.Pop3Server;
using SmtpProtocolServer = Rnwood.SmtpServer.SmtpServer;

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
            Port = 0,
            ImapPort = 0,
            Pop3Port = 0,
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

        using var smtpServer = new SmtpProtocolServer(
            Rnwood.SmtpServer.ServerOptions.Builder()
                .WithPort(options.Port)
                .WithAllowRemoteConnections(options.AllowRemoteConnections)
                .WithEnableIpV6(false)
                .Build());
        var imapServer = new ImapServer(optionsMonitor, scriptingHost, serviceProvider.GetRequiredService<IServiceScopeFactory>());
        var pop3Server = new Pop3ProtocolServer(optionsMonitor, loggerFactory.CreateLogger<Pop3ProtocolServer>(), serviceProvider.GetRequiredService<IServiceScopeFactory>());

        try
        {
            smtpServer.Start();
            imapServer.TryStart();
            pop3Server.TryStart();

            Assert.Equal(expectedAddress, Assert.Single(smtpServer.ListeningEndpoints).Address);
            await AssertListenerAddressAsync(() => imapServer.ListeningEndpoints, expectedAddress);
            await AssertListenerAddressAsync(Assert.Single(pop3Server.ListeningPorts), expectedAddress);
        }
        finally
        {
            pop3Server.Stop();
            imapServer.Stop();
            smtpServer.Stop();
        }
    }

    private static async Task AssertListenerAddressAsync(Func<IPEndPoint[]> getEndpoints, IPAddress expectedAddress)
    {
        var endpoints = await WaitForListenerEndpointsAsync(getEndpoints);
        Assert.Equal(expectedAddress, Assert.Single(endpoints).Address);
    }

    private static async Task AssertListenerAddressAsync(int port, IPAddress expectedAddress)
    {
        var endpoints = await WaitForListenerEndpointsAsync(() =>
            IPGlobalProperties.GetIPGlobalProperties().GetActiveTcpListeners()
                .Where(endpoint => endpoint.Port == port)
                .ToArray());
        Assert.Equal(expectedAddress, Assert.Single(endpoints).Address);
    }

    private static async Task<IPEndPoint[]> WaitForListenerEndpointsAsync(Func<IPEndPoint[]> getEndpoints)
    {
        DateTime deadline = DateTime.UtcNow.AddSeconds(5);
        IPEndPoint[] endpoints;
        do
        {
            endpoints = getEndpoints();
            if (endpoints.Length > 0)
            {
                return endpoints;
            }

            await Task.Delay(50);
        } while (DateTime.UtcNow < deadline);

        return endpoints;
    }
}

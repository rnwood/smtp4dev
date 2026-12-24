using System.Diagnostics;
using System.Net.Sockets;

namespace MailDemo.Tests;

internal sealed class Smtp4devServer : IAsyncDisposable
{
    private readonly Process _process;
    private readonly Task<string> _stdout;
    private readonly Task<string> _stderr;

    private Smtp4devServer(Process process)
    {
        _process = process;
        _stdout = process.StandardOutput.ReadToEndAsync();
        _stderr = process.StandardError.ReadToEndAsync();
    }

    public static string Binary =>
        Environment.GetEnvironmentVariable("SMTP4DEV_BIN") ?? "smtp4dev";

    public static async Task<Smtp4devServer> StartAsync(IEnumerable<string> args, int readyPort)
    {
        var startInfo = new ProcessStartInfo
        {
            FileName = Binary,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            RedirectStandardInput = true,
            UseShellExecute = false,
        };
        foreach (var arg in args)
        {
            startInfo.ArgumentList.Add(arg);
        }

        var process = Process.Start(startInfo)
            ?? throw new InvalidOperationException($"Could not start {Binary}");

        var server = new Smtp4devServer(process);
        await WaitForPortAsync(readyPort, TimeSpan.FromSeconds(15));
        return server;
    }

    public static async Task WaitForPortAsync(int port, TimeSpan timeout)
    {
        var deadline = DateTime.UtcNow + timeout;
        while (DateTime.UtcNow < deadline)
        {
            try
            {
                using var client = new TcpClient();
                await client.ConnectAsync("127.0.0.1", port);
                return;
            }
            catch (SocketException)
            {
                await Task.Delay(100);
            }
        }

        throw new TimeoutException($"Port {port} did not open within {timeout}.");
    }

    public async Task<string> WaitForStdoutAsync(TimeSpan timeout)
    {
        var stdout = await _stdout.WaitAsync(timeout);
        await _process.WaitForExitAsync().WaitAsync(timeout);
        if (_process.ExitCode != 0)
        {
            throw new InvalidOperationException(
                $"smtp4dev exited with code {_process.ExitCode}.{Environment.NewLine}{await _stderr}");
        }

        return stdout;
    }

    public async ValueTask DisposeAsync()
    {
        if (!_process.HasExited)
        {
            _process.Kill(entireProcessTree: true);
        }

        await _process.WaitForExitAsync();
        _process.Dispose();
    }
}

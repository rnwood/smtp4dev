using System;
using System.Collections.Generic;
using System.ComponentModel.Design;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading;
using System.Threading.Tasks;
using CommandLiners;
using CommandLiners.Options;
using Microsoft.AspNetCore;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Builder.Extensions;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Hosting.Server;
using Microsoft.AspNetCore.Hosting.Server.Features;
using Microsoft.Extensions.Configuration;
using Microsoft.Extensions.Configuration.Json;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Microsoft.Extensions.Hosting.WindowsServices;
using Mono.Options;
using Rnwood.Smtp4dev.Controllers;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Service;
using Serilog;

namespace Rnwood.Smtp4dev
{
    public class Program
    {
        public static bool IsService { get; private set; }

        private static ILogger _log;
        public static Service.ServerLogService ServerLogService { get; private set; }

        public const string Reset = "\u001b[0m";
        public const string Bold = "\u001b[1m";
        public const string White = "\u001b[37m";
        public const string Blue = "\u001b[34m";
        public const string Yellow = "\u001b[33m";

        /// <summary>
        /// Checks if the --delivertostdout flag is present in command line arguments
        /// </summary>
        private static bool IsDeliverToStdoutEnabled(IEnumerable<string> args)
        {
            return args.Any(a => a.StartsWith("--delivertostdout", StringComparison.OrdinalIgnoreCase));
        }

        public static async Task Main(string[] args)
        {
            // Register encoding provider for legacy code pages (ISO-8859-8-i, ISO-8859-1, cp1252, etc.)
            // This must be done before any encoding operations occur
            System.Text.Encoding.RegisterProvider(System.Text.CodePagesEncodingProvider.Instance);

            // Re-enable UTF-7 encoding lookup by name for legacy email messages.
            // .NET 5+ marks UTF-7 as obsolete but the encoding is still accessible via Encoding.UTF7.
            // Some email clients encode headers/bodies as utf-7 and MimeKit resolves charsets by name,
            // so we register a provider that maps the utf-7 name to the built-in instance.
            System.Text.Encoding.RegisterProvider(new Utf7EncodingProvider());

            bool isHelpRequest = args.Any(a => a == "-h" || a == "--help" || a == "-?");

            if (!isHelpRequest && args.Contains("--install-service"))
            {
                SetupStaticLogger(args);
                _log = Log.ForContext<Program>();
                try
                {
                    if (!RuntimeInformation.IsOSPlatform(OSPlatform.Windows))
                    {
                        throw new PlatformNotSupportedException("Service installation is only supported on Windows.");
                    }

                    string exePath = Environment.ProcessPath
                        ?? throw new InvalidOperationException("Could not determine the path to the current executable.");

                    WindowsServiceManager.Install(exePath);
                    _log.Information("Service 'Smtp4dev' installed successfully. Use 'sc.exe start Smtp4dev' or the Services manager to start it.");
                }
                catch (Exception ex)
                {
                    _log.Fatal(ex.Message);
                    Environment.Exit(1);
                }
                finally
                {
                    Log.CloseAndFlush();
                }
                return;
            }

            if (!isHelpRequest && args.Contains("--uninstall-service"))
            {
                SetupStaticLogger(args);
                _log = Log.ForContext<Program>();
                try
                {
                    if (!RuntimeInformation.IsOSPlatform(OSPlatform.Windows))
                    {
                        throw new PlatformNotSupportedException("Service uninstallation is only supported on Windows.");
                    }

                    WindowsServiceManager.Uninstall();
                    _log.Information("Service 'Smtp4dev' uninstalled successfully.");
                }
                catch (Exception ex)
                {
                    _log.Fatal(ex.Message);
                    Environment.Exit(1);
                }
                finally
                {
                    Log.CloseAndFlush();
                }
                return;
            }

            try
            {




                var host = await StartApp(args, false, null);

                if (host == null)
                {
                    Environment.Exit(1);
                }
                else
                {
                    // Check if we should run TUI mode
                    var cmdLineOptions = host.Services.GetRequiredService<CommandLineOptions>();
                    if (cmdLineOptions.UseTui)
                    {
                        var dataDir = DirectoryHelper.GetDataDir(cmdLineOptions);
                        var tuiApp = new Rnwood.Smtp4dev.TUI.TerminalGuiApp(host, dataDir);
                        tuiApp.Run();
                    }
                    else
                    {
                        await host.WaitForShutdownAsync();
                    }
                }
                Log.Information("Exiting");
            }
            catch (CommandLineOptionsException ex)
            {
                if (ex.IsHelpRequest)
                {
                    Log.Information(ex.Message);
                }
                else
                {
                    Log.Fatal(ex.Message);
                    Environment.Exit(1);
                }
            }
            catch (Exception ex)
            {
                Log.Fatal(ex, "A unhandled exception occurred.");
                Environment.Exit(1);
            }
            finally
            {
                Log.CloseAndFlush();
            }
        }

        public static async Task<IHost> StartApp(IEnumerable<string> args, bool isDesktopApp, Action<CommandLineOptions> fixedOptions)
        {
            SetupStaticLogger(args);
            _log = Log.ForContext<Program>();

            string version = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyInformationalVersionAttribute>().InformationalVersion;

            // Check if delivertostdout is enabled - if so, splash screen goes to stderr to keep stdout clean for message content
            bool deliverToStdout = IsDeliverToStdoutEnabled(args);
            
            // Only use ANSI colors if the target output stream is not redirected
            bool useColors = deliverToStdout ? !Console.IsErrorRedirected : !Console.IsOutputRedirected;
            string blue = useColors ? Blue : "";
            string yellow = useColors ? Yellow : "";
            string bold = useColors ? Bold : "";
            string white = useColors ? White : "";
            string reset = useColors ? Reset : "";

            string[] envelope = [
        $"{blue}┌────────────.{reset}",
            $"{blue}|\\          / \\{reset}    {yellow}version {version}",
            $"{blue}| \\        /   \\{reset}   {yellow}https://github.com/smtp4dev/smtp4dev.github.io",
            $"{blue}|  {bold}{white}smtp4dev{reset}{blue}    /{reset}  {yellow}{System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription}",
            $"{blue}|             /{reset}",
            $"{blue}└────────────'{reset}",
        $"{reset}" ];
            
            // Write splash screen to stderr when delivertostdout is enabled, stdout otherwise
            var splashOutput = deliverToStdout ? Console.Error : Console.Out;
            foreach (var line in envelope)
            {
                splashOutput.WriteLine(line);
            }


            _log.Information("smtp4dev version {version}", version);
            _log.Information("https://github.com/smtp4dev/smtp4dev.github.io");
            _log.Information(".NET Core runtime version: {netcoreruntime}", System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription);


            if (!Debugger.IsAttached && args.Contains("--service"))
            {
                if (!WindowsServiceHelpers.IsWindowsService())
                {
                    throw new CommandLineOptionsException(
                        "The --service flag is only valid when the application is running under the Windows Service Control Manager.\n" +
                        "To install smtp4dev as a Windows service, run: smtp4dev --install-service\n" +
                        "Then start it with: sc.exe start Smtp4dev");
                }
                IsService = true;
            }

            MapOptions<CommandLineOptions> commandLineOptions = CommandLineParser.TryParseCommandLine(args, isDesktopApp);

            CommandLineOptions cmdLineOptions = new CommandLineOptions();
            new ConfigurationBuilder().AddCommandLineOptions(commandLineOptions).Build().Bind(cmdLineOptions);
            fixedOptions?.Invoke(cmdLineOptions);

            if (!string.IsNullOrEmpty(cmdLineOptions.InstallPath))
            {
                Directory.SetCurrentDirectory(cmdLineOptions.InstallPath);
            }

            _log.Information("Install location: {installpath}", Directory.GetCurrentDirectory());

            var host = BuildWebHost(args.Where(arg => arg != "--service").ToArray(), cmdLineOptions, commandLineOptions);



            await host.StartAsync();


            var addressesFeature = host.Services.GetRequiredService<IServer>().Features.Get<IServerAddressesFeature>();
            var urls = addressesFeature.Addresses;

            foreach (var url in urls)
            {
                _log.Information("Now listening on: {url}", url);
            }

            return host;


        }


        private static string GetContentRoot()
        {
            string installLocation = AppContext.BaseDirectory;

            if (Directory.Exists(Path.Join(installLocation, "wwwroot")))
            {
                return installLocation;
            }

            string cwd = Directory.GetCurrentDirectory();
            if (Directory.Exists(Path.Join(cwd, "wwwroot")))
            {
                return cwd;
            }

            throw new ApplicationException($"Unable to find wwwroot in either '{installLocation}' or the CWD '{cwd}'");
        }

        private static IHost BuildWebHost(string[] args, CommandLineOptions cmdLineOptions, MapOptions<CommandLineOptions> commandLineOptions)
        {
            var contentRoot = GetContentRoot();
            var dataDir = GetOrCreateDataDir(cmdLineOptions, contentRoot);
            _log.Information("DataDir: {dataDir}", dataDir);
            Directory.SetCurrentDirectory(dataDir);

            var cb = new ConfigurationBuilder()
                            .SetBasePath(contentRoot)
                            .AddJsonFile("appsettings.json", optional: false, reloadOnChange: true);

            _log.Information("Default settings file: {file}", Path.Join(contentRoot, "appsettings.json"));

            if (!cmdLineOptions.NoUserSettings)
            {
                cb = cb.AddJsonFile(Path.Join(dataDir, "appsettings.json"), optional: true, reloadOnChange: true);

                _log.Information("User settings file: {file}", Path.Join(dataDir, "appsettings.json"));
            }

            cb.AddEnvironmentVariables()
                .AddCommandLineOptions(commandLineOptions);
            var config = cb.Build();

            IHostBuilder builder = Host.CreateDefaultBuilder(args)
                .UseSerilog()
                .UseContentRoot(contentRoot)
                .ConfigureAppConfiguration(
                    (hostingContext, configBuilder) =>
                    {
                        var env = hostingContext.HostingEnvironment;

                        configBuilder.Sources.Clear();
                        foreach (var source in cb.Sources)
                        {
                            configBuilder.Sources.Add(source);
                        }
                        hostingContext.HostingEnvironment.EnvironmentName = config["Environment"];

                        if (cmdLineOptions.DebugSettings)
                        {
                            Console.Error.WriteLine(JsonSerializer.Serialize(new SettingsDebugInfo
                            {
                                CmdLineArgs = Environment.GetCommandLineArgs(),
                                CmdLineOptions = cmdLineOptions,
                                Sources = cb.Sources.Select(s =>
                                {
                                    var source = new ConfigurationBuilder().Add(s).Build();

                                    return new SettingsSourceDebugInfo
                                    {
                                        Description = s is JsonConfigurationSource js ? js.FileProvider.GetFileInfo(js.Path).PhysicalPath : s.ToString(),
                                        ServerOptions = source.GetSection("ServerOptions").Get<ServerOptionsSource>(),
                                        RelayOption = source.GetSection("RelayOptions").Get<RelayOptionsSource>(),
                                        DesktopOptions = source.GetSection("DesktopOptions").Get<DesktopOptionsSource>()
                                    };
                                }).ToArray(),
                                Result = new SettingsResultDebugInfo
                                {
                                    ServerOptions = config.GetSection("ServerOptions").Get<ServerOptions>(),
                                    RelayOption = config.GetSection("RelayOptions").Get<RelayOptions>(),
                                    DesktopOptions = config.GetSection("DesktopOptions").Get<DesktopOptions>()
                                }
                            }, SettingsDebugInfoSerializationContext.Default.SettingsDebugInfo));
                        }


                    });


            builder.ConfigureWebHostDefaults((c) =>
            {
                c.UseStartup<Startup>();
                c.UseShutdownTimeout(TimeSpan.FromSeconds(10));


                ServerOptions serverOptions = config.GetSection("ServerOptions").Get<ServerOptions>();

                if (!string.IsNullOrEmpty(cmdLineOptions.Urls))
                {
                    c.UseUrls(cmdLineOptions.Urls.Split(';', StringSplitOptions.RemoveEmptyEntries).Select(u => u.Trim()).ToArray());

                }
                else if (!string.IsNullOrEmpty(serverOptions.Urls))
                {
                    c.UseUrls(serverOptions.Urls.Split(';', StringSplitOptions.RemoveEmptyEntries).Select(u => u.Trim()).ToArray());
                }

                c.ConfigureServices((webBuilderContext, services) =>
                {
                    services.AddSingleton(cmdLineOptions);
                    services.AddSingleton(commandLineOptions);
                    services.AddHostedService(sp => (Smtp4devServer)sp.GetRequiredService<ISmtp4devServer>());
                    services.AddHostedService(sp => sp.GetRequiredService<ImapServer>());
                    services.AddHostedService(sp => sp.GetRequiredService<Rnwood.Smtp4dev.Server.Pop3.Pop3Server>());
                });
            });

            builder.UseWindowsService(s => s.ServiceName = "smtp4dev");




            return builder.Build();
        }

        private static string GetOrCreateDataDir(CommandLineOptions cmdLineOptions, string contentRoot)
        {
            string dataDir;

            if (Service.HostingEnvironmentHelper.IsRunningInProcessIIS())
            {
                // Under IIS in-process hosting, use a subdirectory of the content root so that
                // the user settings file is loaded from the same location it is saved to.
                // An explicit --baseappdatapath still takes precedence if specified.
                dataDir = !string.IsNullOrEmpty(cmdLineOptions.BaseAppDataPath)
                    ? cmdLineOptions.BaseAppDataPath
                    : Path.Join(contentRoot, "smtp4dev");
            }
            else
            {
                dataDir = DirectoryHelper.GetDataDir(cmdLineOptions);
            }

            if (!Directory.Exists(dataDir))
            {
                Directory.CreateDirectory(dataDir);
            }
            return dataDir;
        }

        public static void SetupStaticLogger(IEnumerable<string> args)
        {
            // Ensure UTF-8 console output for proper emoji/color support
            ConsoleHelper.EnsureUtf8Console();
            
            try
            {
                IConfigurationRoot configuration =
                   new ConfigurationBuilder()
                       .AddJsonFile("appsettings.json")
                       .Build();

                ServerLogService = new Service.ServerLogService();

                var logConfigBuilder = new LoggerConfiguration()
                    .WriteTo.Sink(ServerLogService);
                
                // Determine whether to use emojis based on terminal support
                bool useEmoji = ConsoleHelper.IsEmojiSupported;
                
                // Check if delivertostdout is enabled - if so, logs go to stderr to keep stdout clean for message content
                bool deliverToStdout = IsDeliverToStdoutEnabled(args);
                
                // Configure console logging with our custom formatter and sink
                // When delivertostdout is enabled, write to stderr; otherwise write to stdout
                logConfigBuilder.WriteTo.Sink(new Service.ConsoleStreamSink(
                    new ColoredConsoleFormatter(useEmoji),
                    useStdErr: deliverToStdout
                ));
                
                // Read other config from appsettings (log levels, enrichers, file sink, etc.)
                // but skip the console sink from config since we're setting it programmatically
                logConfigBuilder.ReadFrom.Configuration(configuration, new Serilog.Settings.Configuration.ConfigurationReaderOptions
                {
                    SectionName = "Serilog"
                });
                    
                if (args.Any(a => a.Equals("--service", StringComparison.OrdinalIgnoreCase)))
                {
#pragma warning disable CA1416 // Validate platform compatibility
                    logConfigBuilder.WriteTo.EventLog("smtp4dev");
#pragma warning restore CA1416 // Validate platform compatibility
                }
                Log.Logger = logConfigBuilder
                    .CreateLogger();
            }
            catch
            {
                //Ensure output goes somewhere if there's a config error.
                ServerLogService = new Service.ServerLogService();
                
                // Check if delivertostdout is enabled to route error logs to the correct stream
                bool deliverToStdout = IsDeliverToStdoutEnabled(args);
                
                var logConfigBuilder = new LoggerConfiguration().WriteTo.Sink(ServerLogService);
                if (args.Any(a => a.Equals("--service", StringComparison.OrdinalIgnoreCase)))
                {
#pragma warning disable CA1416 // Validate platform compatibility
                    logConfigBuilder.WriteTo.EventLog("smtp4dev");
#pragma warning restore CA1416 // Validate platform compatibility
                }
                else
                {
                    // Use the custom sink to ensure logs go to the correct stream even on error
                    logConfigBuilder.WriteTo.Sink(new Service.ConsoleStreamSink(
                        new ColoredConsoleFormatter(),
                        useStdErr: deliverToStdout
                    ));
                }
                Log.Logger = logConfigBuilder.CreateLogger();
                throw;
            }


        }
    }

    internal class SettingsDebugInfo
    {
        public string[] CmdLineArgs { get; set; }
        public CommandLineOptions CmdLineOptions { get; set; }

        public SettingsSourceDebugInfo[] Sources { get; set; }
        public SettingsResultDebugInfo Result { get; set; }
    }

    internal class SettingsSourceDebugInfo
    {
        public string Description { get; set; }
        public ServerOptionsSource ServerOptions { get; set; }
        public RelayOptionsSource RelayOption { get; set; }
        public DesktopOptionsSource DesktopOptions { get; set; }
    }

    internal class SettingsResultDebugInfo
    {
        public ServerOptions ServerOptions { get; set; }
        public RelayOptions RelayOption { get; set; }
        public DesktopOptions DesktopOptions { get; set; }
    }


    [JsonSourceGenerationOptions(WriteIndented = true)]
    [JsonSerializable(typeof(SettingsDebugInfo))]
    internal partial class SettingsDebugInfoSerializationContext : JsonSerializerContext
    {

    }

    /// <summary>
    /// Re-enables UTF-7 encoding for legacy email parsing on .NET 9+.
    ///
    /// Background: .NET 9+ blocks <c>Encoding.GetEncoding("utf-7")</c> and
    /// <c>Encoding.GetEncoding(65000)</c> with a <see cref="NotSupportedException"/>
    /// before registered providers are consulted for the codepage path.
    /// However, the NAME-based path (<c>Encoding.GetEncoding(string)</c>) DOES
    /// consult providers first.
    ///
    /// MimeKit resolves charset names by converting "utf-7" → codepage 65000 and
    /// calling <c>Encoding.GetEncoding(65000)</c> — which throws. To work around this
    /// we return a <see cref="Utf7WrapperEncoding"/> whose <c>CodePage</c> is set to
    /// a private-use value (65002) that is NOT blocked by .NET. MimeKit then caches
    /// "utf-7" → 65002 and calls <c>Encoding.GetEncoding(65002)</c>, which our
    /// provider intercepts and returns the working wrapper.
    /// </summary>
    internal sealed class Utf7EncodingProvider : System.Text.EncodingProvider
    {
        private static readonly Utf7WrapperEncoding _instance = new();

        public override System.Text.Encoding GetEncoding(string name)
        {
            if (name is null) return null;
            return name.Equals("utf-7", StringComparison.OrdinalIgnoreCase)
                || name.Equals("utf7", StringComparison.OrdinalIgnoreCase)
                || name.Equals("unicode-1-1-utf-7", StringComparison.OrdinalIgnoreCase)
                || name.Equals("csunicode11utf7", StringComparison.OrdinalIgnoreCase)
                ? _instance : null;
        }

        // 65002 is our private-use stand-in for UTF-7; it is not in .NET's internal
        // encoding table so providers ARE consulted for it.
        public override System.Text.Encoding GetEncoding(int codepage)
            => codepage == 65002 ? _instance : null;
    }

    /// <summary>
    /// A thin wrapper around <see cref="System.Text.Encoding.UTF7"/> that reports
    /// codepage 65002 instead of 65000, allowing it to be retrieved via
    /// <c>Encoding.GetEncoding(65002)</c> without hitting .NET 9+'s UTF-7 block.
    /// All actual encoding/decoding is delegated to the real UTF-7 encoding.
    /// </summary>
    internal sealed class Utf7WrapperEncoding : System.Text.Encoding
    {
#pragma warning disable SYSLIB0001
        private static readonly System.Text.Encoding Inner = System.Text.Encoding.UTF7;
#pragma warning restore SYSLIB0001

        // Report 65002 so MimeKit caches this codepage instead of the blocked 65000.
        public override int CodePage => 65002;
        public override string WebName => "utf-7";
        public override string EncodingName => "Unicode (UTF-7)";
        public override string HeaderName => "utf-7";
        public override string BodyName => "utf-7";
        public override bool IsMailNewsDisplay => true;
        public override bool IsMailNewsSave => true;

        public override int GetByteCount(char[] chars, int index, int count)
            => Inner.GetByteCount(chars, index, count);
        public override int GetBytes(char[] chars, int charIndex, int charCount, byte[] bytes, int byteIndex)
            => Inner.GetBytes(chars, charIndex, charCount, bytes, byteIndex);
        public override int GetCharCount(byte[] bytes, int index, int count)
            => Inner.GetCharCount(bytes, index, count);
        public override int GetChars(byte[] bytes, int byteIndex, int byteCount, char[] chars, int charIndex)
            => Inner.GetChars(bytes, byteIndex, byteCount, chars, charIndex);
        public override int GetMaxByteCount(int charCount) => Inner.GetMaxByteCount(charCount);
        public override int GetMaxCharCount(int byteCount) => Inner.GetMaxCharCount(byteCount);
        public override System.Text.Decoder GetDecoder() => Inner.GetDecoder();
        public override System.Text.Encoder GetEncoder() => Inner.GetEncoder();
    }
}


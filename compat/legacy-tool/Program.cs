using System.Diagnostics;
using System.IO.Compression;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace Rnwood.Smtp4dev.LegacyLauncher;

/// <summary>
/// Compatibility entry point for the historical .NET global tool package
/// <c>Rnwood.Smtp4dev</c>. It runs the bundled native Rust smtp4dev binary for
/// the current platform using the same command-line arguments, stdio and exit
/// code, keeping <c>dotnet tool install/update -g Rnwood.Smtp4dev</c> seamless
/// across the .NET-to-Rust runtime migration.
/// </summary>
internal static class Program
{
    private static int Main(string[] args)
    {
        var appDir = AppContext.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        var payloadZip = Path.Combine(appDir, "payload.zip");
        string baseDir;
        if (File.Exists(payloadZip))
        {
            try
            {
                baseDir = EnsurePayloadExtracted(payloadZip);
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine($"Failed to extract bundled smtp4dev payload: {ex.Message}");
                return 1;
            }
        }
        else
        {
            baseDir = appDir;
        }

        var rid = RuntimeIdentifier();
        var exeName = OperatingSystem.IsWindows() ? "smtp4dev.exe" : "smtp4dev";
        var native = Path.Combine(baseDir, "native", rid, exeName);
        if (!File.Exists(native))
        {
            var available = Directory.Exists(Path.Combine(baseDir, "native"))
                ? string.Join(", ", Directory.GetDirectories(Path.Combine(baseDir, "native")).Select(Path.GetFileName))
                : "(none)";
            Console.Error.WriteLine($"smtp4dev native runtime for '{rid}' was not found in '{baseDir}'. Available runtimes: {available}.");
            return 1;
        }

        if (!OperatingSystem.IsWindows())
        {
            try
            {
                var mode = File.GetUnixFileMode(native);
                mode |= UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute
                    | UnixFileMode.GroupRead | UnixFileMode.GroupExecute
                    | UnixFileMode.OtherRead | UnixFileMode.OtherExecute;
                File.SetUnixFileMode(native, mode);
            }
            catch
            {
                // Best effort; extraction normally preserves executable bits.
            }
        }

        var forwarded = new List<string>();
        var helpOnly = args.Any(a => a is "--help" or "-h" or "-?");
        var hasInstallPath = args.Any(a => a.StartsWith("--installpath=", StringComparison.OrdinalIgnoreCase));
        if (!hasInstallPath && !helpOnly)
        {
            forwarded.Add($"--installpath={baseDir}");
        }
        forwarded.AddRange(args);

        var startInfo = new ProcessStartInfo(native)
        {
            UseShellExecute = false,
        };
        foreach (var arg in forwarded)
        {
            startInfo.ArgumentList.Add(arg);
        }

        using var process = Process.Start(startInfo);
        if (process is null)
        {
            Console.Error.WriteLine($"Failed to start native smtp4dev runtime '{native}'.");
            return 1;
        }
        process.WaitForExit();
        return process.ExitCode;
    }

    private static string EnsurePayloadExtracted(string payloadZip)
    {
        string cacheRoot;
        if (OperatingSystem.IsWindows())
        {
            cacheRoot = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "smtp4dev", "tool-payload");
        }
        else if (OperatingSystem.IsMacOS())
        {
            cacheRoot = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
                "Library", "Caches", "smtp4dev", "tool-payload");
        }
        else
        {
            var xdgCache = Environment.GetEnvironmentVariable("XDG_CACHE_HOME");
            if (!string.IsNullOrWhiteSpace(xdgCache))
            {
                cacheRoot = Path.Combine(xdgCache, "smtp4dev", "tool-payload");
            }
            else
            {
                cacheRoot = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
                    ".cache", "smtp4dev", "tool-payload");
            }
        }

        string hash;
        using (var stream = File.OpenRead(payloadZip))
        using (var sha = SHA256.Create())
        {
            hash = Convert.ToHexString(sha.ComputeHash(stream)).ToLowerInvariant();
        }
        var target = Path.Combine(cacheRoot, hash);
        var marker = Path.Combine(target, ".complete");
        if (File.Exists(marker))
        {
            return target;
        }

        Directory.CreateDirectory(cacheRoot);
        var temp = Path.Combine(cacheRoot, hash + "-" + Guid.NewGuid().ToString("N"));
        try
        {
            ZipFile.ExtractToDirectory(payloadZip, temp);
            File.WriteAllText(Path.Combine(temp, ".complete"), hash);
            if (Directory.Exists(target))
            {
                try
                {
                    Directory.Delete(target, recursive: true);
                }
                catch
                {
                    // Another process may be using the previous partial extraction.
                }
            }
            try
            {
                Directory.Move(temp, target);
            }
            catch (IOException) when (File.Exists(marker))
            {
                Directory.Delete(temp, recursive: true);
            }
        }
        catch
        {
            if (Directory.Exists(temp))
            {
                try { Directory.Delete(temp, recursive: true); } catch { }
            }
            throw;
        }
        return target;
    }

    private static string RuntimeIdentifier()
    {
        var rid = RuntimeInformation.RuntimeIdentifier.ToLowerInvariant();
        if (rid is "win-x64" or "win-arm64" or "linux-x64" or "linux-arm64" or "linux-arm"
            or "linux-musl-x64" or "linux-musl-arm64" or "osx-x64" or "osx-arm64")
        {
            return rid;
        }

        var arch = RuntimeInformation.ProcessArchitecture switch
        {
            Architecture.X64 => "x64",
            Architecture.Arm64 => "arm64",
            Architecture.Arm => "arm",
            _ => "x64",
        };

        if (OperatingSystem.IsWindows()) return $"win-{arch}";
        if (OperatingSystem.IsMacOS()) return $"osx-{arch}";
        if (OperatingSystem.IsLinux())
        {
            var musl = File.Exists("/etc/alpine-release")
                || Directory.EnumerateFiles("/lib", "ld-musl-*.so.1").Any()
                || Directory.EnumerateFiles("/usr/lib", "ld-musl-*.so.1").Any();
            return musl ? $"linux-musl-{arch}" : $"linux-{arch}";
        }
        return $"linux-{arch}";
    }
}

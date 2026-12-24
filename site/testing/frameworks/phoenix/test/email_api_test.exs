defmodule MailDemo.EmailApiTest do
  use ExUnit.Case, async: false

  alias MailDemo.Mailer

  @api "http://127.0.0.1:5001"

  setup do
    bin = System.get_env("SMTP4DEV_BIN", "smtp4dev")
    executable = System.find_executable(bin) || raise "smtp4dev executable not found: #{bin}"

    args = [
      "--smtpport=2526",
      "--urls=#{@api}",
      "--imapport=0",
      "--pop3port=0",
      "--db=",
      "--nousersettings"
    ]

    port = Port.open({:spawn_executable, executable}, [:binary, :exit_status, args: args])

    wait_for_port(2526)
    wait_for_api()

    on_exit(fn -> stop(port) end)
    :ok
  end

  test "asserts welcome email through the REST API" do
    assert {:ok, 200, _body} = http_request(:delete, "/api/Messages/*")
    assert {:ok, _receipt} = Mailer.deliver_welcome("grace@example.com", "Grace", 2526)

    message = wait_for_welcome_message(40)

    assert message["from"] =~ "dev@example.com"
    assert "grace@example.com" in message["to"]

    {:ok, 200, raw} = http_request(:get, "/api/Messages/#{message["id"]}/raw")
    assert raw =~ "Subject: Welcome aboard"
    assert raw =~ "Hello Grace, your account is ready."

    {:ok, 200, plain} = http_request(:get, "/api/Messages/#{message["id"]}/plaintext")
    assert plain =~ "Hello Grace, your account is ready."
  end

  defp wait_for_welcome_message(attempts) when attempts > 0 do
    {:ok, 200, body} = http_request(:get, "/api/Messages?pageSize=50")
    results = Jason.decode!(body)["results"]

    case Enum.find(results, &(&1["subject"] == "Welcome aboard")) do
      nil ->
        Process.sleep(150)
        wait_for_welcome_message(attempts - 1)

      message ->
        message
    end
  end

  defp wait_for_welcome_message(0), do: flunk("Welcome email was not captured")

  defp wait_for_api(attempts \\ 100)
  defp wait_for_api(0), do: flunk("smtp4dev API did not become ready")

  defp wait_for_api(attempts) do
    case http_request(:get, "/api/Messages?pageSize=50") do
      {:ok, 200, _body} ->
        :ok

      _other ->
        Process.sleep(150)
        wait_for_api(attempts - 1)
    end
  end

  defp wait_for_port(port, attempts \\ 150)
  defp wait_for_port(_port, 0), do: flunk("SMTP port did not open")

  defp wait_for_port(port, attempts) do
    case :gen_tcp.connect(~c"127.0.0.1", port, [], 300) do
      {:ok, socket} ->
        :gen_tcp.close(socket)

      {:error, _reason} ->
        Process.sleep(100)
        wait_for_port(port, attempts - 1)
    end
  end

  defp http_request(method, path) do
    url = String.to_charlist(@api <> path)

    case :httpc.request(method, {url, []}, [timeout: 10_000, connect_timeout: 5_000], body_format: :binary) do
      {:ok, {{_version, status, _reason}, _headers, body}} -> {:ok, status, body}
      {:error, reason} -> {:error, reason}
    end
  end

  defp stop(port) do
    case Port.info(port, :os_pid) do
      {:os_pid, os_pid} ->
        if match?({:win32, _}, :os.type()) do
          System.cmd("taskkill", ["/PID", Integer.to_string(os_pid), "/F"], stderr_to_stdout: true)
        else
          System.cmd("kill", [Integer.to_string(os_pid)], stderr_to_stdout: true)
        end

        Port.close(port)

      nil ->
        :ok
    end
  rescue
    ArgumentError -> :ok
  end
end

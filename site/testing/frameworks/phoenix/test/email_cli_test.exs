defmodule MailDemo.EmailCliTest do
  use ExUnit.Case, async: false

  alias MailDemo.Mailer

  @begin_marker "--- BEGIN SMTP4DEV MESSAGE ---"
  @end_marker "--- END SMTP4DEV MESSAGE ---"

  test "captures welcome email from smtp4dev stdout" do
    bin = System.get_env("SMTP4DEV_BIN", "smtp4dev")
    executable = System.find_executable(bin) || raise "smtp4dev executable not found: #{bin}"

    args = [
      "--delivertostdout=*",
      "--exitafter=1",
      "--smtpport=2525",
      "--imapport=0",
      "--pop3port=0",
      "--db=",
      "--nousersettings",
      "--urls=http://127.0.0.1:0"
    ]

    port = Port.open({:spawn_executable, executable}, [:binary, :exit_status, args: args])

    wait_for_port(2525)

    assert {:ok, _receipt} = Mailer.deliver_welcome("ada@example.com", "Ada", 2525)

    output = collect_output(port, "", 15_000)
    raw = output |> String.split(@begin_marker, parts: 2) |> List.last()
    raw = raw |> String.split(@end_marker, parts: 2) |> hd()

    assert raw =~ "To: ada@example.com"
    assert raw =~ "Subject: Welcome aboard"
    assert raw =~ "Hello Ada, your account is ready."
  end

  defp collect_output(port, acc, timeout) do
    receive do
      {^port, {:data, data}} -> collect_output(port, acc <> data, timeout)
      {^port, {:exit_status, 0}} -> acc
      {^port, {:exit_status, status}} -> flunk("smtp4dev exited with #{status}:\n#{acc}")
    after
      timeout ->
        Port.close(port)
        flunk("smtp4dev did not exit in time. Output so far:\n#{acc}")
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
end

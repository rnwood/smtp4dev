require "test_helper"

class EmailCliTest < ActionDispatch::IntegrationTest
  test "captures welcome email from CLI stdout" do
    pid, stdout = Smtp4dev.start(
      [
        "--delivertostdout=*",
        "--exitafter=1",
        "--smtpport=2525",
        "--imapport=0",
        "--pop3port=0",
        "--db=",
        "--nousersettings",
        "--urls=http://127.0.0.1:0",
      ],
      ready_port: 2525,
      capture_stdout: true,
    )

    begin
      post "/welcome", params: { name: "Ada", to: "ada@example.com" }, as: :json
      assert_response :accepted
      output, exit_code = Smtp4dev.wait_for_cli(pid, stdout)
    ensure
      Smtp4dev.stop(pid)
    end

    assert_equal 0, exit_code, output
    raw = output.split("--- BEGIN SMTP4DEV MESSAGE ---", 2)[1]
                .split("--- END SMTP4DEV MESSAGE ---", 2)[0]

    assert_includes raw, "To: ada@example.com"
    assert_includes raw, "Subject: Welcome aboard"
    assert_includes raw, "Hello Ada, your account is ready."
  end
end

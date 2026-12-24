require "test_helper"

class EmailApiTest < ActionDispatch::IntegrationTest
  API = "http://127.0.0.1:5001"

  test "asserts welcome email through the REST API" do
    original_settings = ActionMailer::Base.smtp_settings
    ActionMailer::Base.smtp_settings = original_settings.merge(port: 2526)

    pid, = Smtp4dev.start(
      [
        "--smtpport=2526",
        "--urls=#{API}",
        "--imapport=0",
        "--pop3port=0",
        "--db=",
        "--nousersettings",
      ],
      ready_port: 2526,
    )

    begin
      Smtp4dev.wait_for_api(API)
      Smtp4dev.api_json(API, "/api/Messages/*", method: :delete)

      post "/welcome", params: { name: "Grace", to: "grace@example.com" }, as: :json
      assert_response :accepted

      message = nil
      deadline = Time.now + 10
      while message.nil?
        listing = Smtp4dev.api_json(API, "/api/Messages?pageSize=50")
        message = listing["results"].find { |item| item["subject"] == "Welcome aboard" }
        next if message

        flunk "Welcome email was not captured" if Time.now > deadline
        sleep 0.15
      end

      assert_includes message["from"], "dev@example.com"
      assert_includes message["to"], "grace@example.com"

      raw = Smtp4dev.api_text(API, "/api/Messages/#{message['id']}/raw")
      assert_includes raw, "Subject: Welcome aboard"
      assert_includes raw, "Hello Grace, your account is ready."

      plain = Smtp4dev.api_text(API, "/api/Messages/#{message['id']}/plaintext")
      assert_includes plain, "Hello Grace, your account is ready."
    ensure
      Smtp4dev.stop(pid)
      ActionMailer::Base.smtp_settings = original_settings
    end
  end
end

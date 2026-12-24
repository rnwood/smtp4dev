require_relative "boot"

require "rails"
require "action_controller/railtie"
require "action_mailer/railtie"

Bundler.require(*Rails.groups)

module Maildemo
  class Application < Rails::Application
    config.root = File.expand_path("..", __dir__)
    config.load_defaults 8.0
    config.eager_load = false
    config.secret_key_base = "test-only-secret-key-base"
    config.hosts.clear

    config.action_mailer.delivery_method = :smtp
    config.action_mailer.perform_deliveries = true
    config.action_mailer.raise_delivery_errors = true
    config.action_mailer.smtp_settings = {
      address: "127.0.0.1",
      port: 2525,
      enable_starttls: false,
      open_timeout: 5,
      read_timeout: 5,
    }
  end
end

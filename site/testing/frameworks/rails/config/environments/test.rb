Rails.application.configure do
  config.enable_reloading = false
  config.eager_load = false
  config.consider_all_requests_local = true
  config.action_controller.perform_caching = false
  config.action_dispatch.show_exceptions = :none
  config.active_support.deprecation = :stderr
  config.logger = Logger.new(nil)
  config.log_level = :fatal
  config.hosts.clear
end

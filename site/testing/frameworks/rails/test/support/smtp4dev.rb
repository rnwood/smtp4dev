require "json"
require "net/http"
require "socket"
require "uri"

module Smtp4dev
  module_function

  def binary
    ENV.fetch("SMTP4DEV_BIN", "smtp4dev")
  end

  def start(args, ready_port:, capture_stdout: false)
    read_io = write_io = nil
    if capture_stdout
      read_io, write_io = IO.pipe
      out = write_io
    else
      out = File::NULL
    end

    pid = Process.spawn(binary, *args, out: out, err: File::NULL)
    write_io&.close
    wait_for_port(ready_port)
    [pid, read_io]
  end

  def stop(pid)
    return unless pid

    begin
      Process.kill("KILL", pid)
    rescue Errno::ESRCH
      # already exited
    end
    begin
      Process.wait(pid)
    rescue Errno::ECHILD
      # already reaped
    end
  end

  def wait_for_port(port, timeout: 15)
    deadline = Time.now + timeout
    loop do
      begin
        TCPSocket.new("127.0.0.1", port).close
        return
      rescue Errno::ECONNREFUSED, Errno::EHOSTUNREACH
        raise "Port #{port} did not open within #{timeout}s" if Time.now > deadline
        sleep 0.1
      end
    end
  end

  def wait_for_api(base, timeout: 15)
    deadline = Time.now + timeout
    loop do
      begin
        return if api_response(base, "/api/Messages?pageSize=50").is_a?(Net::HTTPSuccess)
      rescue StandardError
        # smtp4dev has not started listening yet
      end
      raise "smtp4dev API did not become ready" if Time.now > deadline
      sleep 0.15
    end
  end

  def wait_for_cli(pid, io, timeout: 15)
    output = +""
    status = nil
    deadline = Time.now + timeout
    loop do
      ready = IO.select([io], nil, nil, 0.2)
      if ready
        begin
          output << io.read_nonblock(8192)
        rescue IO::WaitReadable
          # no data yet
        rescue EOFError
          # process closed stdout
        end
      end

      _, status = Process.wait2(pid, Process::WNOHANG)
      break if status
      raise "smtp4dev did not exit within #{timeout}s" if Time.now > deadline
    end

    begin
      output << io.read
    rescue IOError
      # stream already closed
    end
    io.close unless io.closed?
    [output, status.exitstatus]
  end

  def api_json(base, path, method: :get)
    response = api_response(base, path, method: method)
    unless response.is_a?(Net::HTTPSuccess)
      raise "#{method.upcase} #{path} returned HTTP #{response.code}"
    end
    response.body.to_s.empty? ? {} : JSON.parse(response.body)
  end

  def api_text(base, path)
    response = api_response(base, path)
    raise "GET #{path} returned HTTP #{response.code}" unless response.is_a?(Net::HTTPSuccess)
    response.body.to_s
  end

  def api_response(base, path, method: :get)
    uri = URI.join("#{base}/", path.sub(%r{\A/}, ""))
    request = method == :delete ? Net::HTTP::Delete.new(uri) : Net::HTTP::Get.new(uri)
    Net::HTTP.start(uri.host, uri.port, open_timeout: 5, read_timeout: 10) do |http|
      http.request(request)
    end
  end
end

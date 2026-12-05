class Apprentice < Formula
  desc "Native Linux desktop app for Muse"
  homepage "https://github.com/Akinus21/apprentice"
  version "{{VERSION}}"
  url "{{URL}}"
  sha256 "{{SHA256}}"

  def install
    bin.install "apprentice"
  end

  # Resident mode: no window at start; notifications + instant
  # quick chat (`apprentice --quick-chat`). Mirrors the systemd user
  # service the Niello image ships.
  service do
    run [opt_bin/"apprentice", "--background"]
    keep_alive true
    log_path var/"log/apprentice.log"
    error_log_path var/"log/apprentice.log"
  end

  test do
    assert_predicate bin/"apprentice", :executable?
  end
end

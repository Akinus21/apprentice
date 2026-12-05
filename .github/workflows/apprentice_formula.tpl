class Apprentice < Formula
  desc "Native Linux desktop app for Muse"
  homepage "https://github.com/Akinus21/apprentice"
  version "{{VERSION}}"
  url "{{URL}}"
  sha256 "{{SHA256}}"

  def install
    bin.install "apprentice"
  end

  test do
    assert_predicate bin/"apprentice", :executable?
  end
end

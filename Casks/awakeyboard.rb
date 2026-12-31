cask "awakeyboard" do
  version "0.1.0"
  sha256 "b1a80fcdfb7652b7879c8ac1a9ab54307110c90240d610b5e512ff7e0b629bd6"

  url "https://github.com/Marco-Dominguez/awakeyboard/releases/download/v#{version}/awakeyboard-#{version}.zip"
  name "awakeyboard"
  desc "Menu bar app that simulates activity to avoid showing as away"
  homepage "https://github.com/Marco-Dominguez/awakeyboard"

  auto_updates true
  depends_on arch: :arm64
  depends_on macos: :ventura

  app "awakeyboard.app"

  uninstall quit:       "io.github.marco-dominguez.awakeyboard",
            login_item: "awakeyboard"

  zap trash: "~/Library/Preferences/io.github.marco-dominguez.awakeyboard.plist"

  caveats <<~EOS
    awakeyboard no está notarizada por Apple. Si macOS no deja abrirla, ve a
    Ajustes del Sistema > Privacidad y seguridad y elige "Abrir de todos modos".
  EOS
end

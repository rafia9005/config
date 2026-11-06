export ZSH="$HOME/.oh-my-zsh"
export HSA_OVERRIDE_GFX_VERSION=8.0.3
ZSH_THEME="robbyrussell"
plugins=(git)

[ -s "$ZSH/oh-my-zsh.sh" ] && source "$ZSH/oh-my-zsh.sh"

export NVM_DIR="$HOME/.nvm"
[ -s "$NVM_DIR/nvm.sh" ] && source "$NVM_DIR/nvm.sh"
[ -s "$NVM_DIR/bash_completion" ] && source "$NVM_DIR/bash_completion"

paths=(
  "/usr/local/bin"
  "$HOME/.npm-global/bin"
#  "$BUN_INSTALL/bin"
#  "$HOME/.bun/bin"
#  "$HOME/.platformsh/bin"
  "$HOME/.config/composer/vendor/bin"
#  "$HOME/.local/bin"
)

for p in "${paths[@]}"; do
  [[ ":$PATH:" != *":$p:"* ]] && PATH="$p:$PATH"
done
export PATH

setopt NO_HUP
setopt NO_MATCH
setopt HIST_IGNORE_DUPS
setopt HIST_IGNORE_SPACE

alias ssh='TERM=xterm-256color ssh'

bindkey "^K" history-search-forward
bindkey "^L" history-search-backward

[[ -s "/home/rafii/.gvm/scripts/gvm" ]] && source "/home/rafii/.gvm/scripts/gvm"
[ -s "/home/rafii/.bun/_bun" ] && source "/home/rafii/.bun/_bun"

export BUN_INSTALL="$HOME/.bun"
export PATH="$BUN_INSTALL/bin:$PATH"
export PATH="$HOME/go/bin:$PATH"
export PATH=$HOME/.local/bin:$PATH
export BUN_INSTALL="$HOME/.bun"
export PATH="$BUN_INSTALL/bin:$PATH"
export PATH="/home/rafii/.local/bin:$PATH"
export PATH="$HOME/bin:$PATH"

export VIBESCORE_API_URL=https://vibescore-be.venturo.pro
export VIBESCORE_API_KEY=vk_92fb85622729f3eb

# opencode
export PATH=/home/rafii/.opencode/bin:$PATH
alias v="nvim"


# QODER_DISPATCHER_PATH v1
path=("$HOME/.qoder/entry" ${path:#"$HOME/.qoder/entry"})
export PATH
# END QODER_DISPATCHER_PATH v1

# >>> oh-my-opencode-slim background subagents >>>
export OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS=true
export OPENCODE_ENABLE_EXA=1
# <<< oh-my-opencode-slim background subagents <<<
export PATH="/home/rafii/fvm/default/bin:$PATH"
export GPG_TTY=$(tty)

send-mail() {
  local to="$1"
  local subject="$2"
  local body="$3"
  local from="rafia9005@gmail.com"
  local key_id="0BDFF64AA8A49F87"

  if [[ -z "$to" || -z "$subject" || -z "$body" ]]; then
    echo "Usage: kirim-gpg <to> <subject> <body>" >&2
    return 1
  fi

  {
    printf "To: %s\r\n" "$to"
    printf "From: %s\r\n" "$from"
    printf "Subject: %s\r\n" "$subject"
    printf "Content-Type: text/plain; charset=UTF-8\r\n"
    printf "\r\n"
    printf "%s\n" "$body" | gpg --batch --yes --armor --clearsign -u "$key_id"
  } | msmtp "$to"
}

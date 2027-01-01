app-name = Next GDrive

## Shared

# Used to format sizes such as "1.5 GB".
decimal-separator = ,
account-removed = Conta { $email } desvinculada. Os arquivos locais foram mantidos.
account-added = Conta { $email } vinculada.
quota-used = { $used } de { $total } usados ({ $free } livres)
quota-used-unlimited = { $used } usados
auth-callback-success = Login concluído. Você pode fechar esta aba e voltar ao Next GDrive.
auth-callback-failure = O login não foi concluído. Volte ao Next GDrive e tente novamente.

# Folders created inside each account folder. Chosen once, on first use.
folder-my-drive = Meu Drive
folder-shared-drives = Drives compartilhados
sync-progress = { $done } de { $total } arquivos, { $bytes_done } de { $bytes_total }
sync-part-downloaded = { $count ->
    [one] 1 baixado ({ $bytes })
   *[other] { $count } baixados ({ $bytes })
}
sync-part-uploaded = { $count ->
    [one] 1 enviado ({ $bytes })
   *[other] { $count } enviados ({ $bytes })
}
sync-part-moved = { $count ->
    [one] 1 movido
   *[other] { $count } movidos
}
sync-part-removed = { $count ->
    [one] 1 removido deste computador
   *[other] { $count } removidos deste computador
}
sync-part-trashed = { $count ->
    [one] 1 enviado para a lixeira do Drive
   *[other] { $count } enviados para a lixeira do Drive
}
sync-part-copies = { $count ->
    [one] 1 cópia em conflito
   *[other] { $count } cópias em conflito
}
sync-part-nothing = nada mudou
sync-conflict-copy = Alterado aqui e no Google Drive; a sua versão foi mantida como { $path }
conflict-type-clash = Mantido como está: um arquivo e uma pasta têm o mesmo nome
conflict-read-only = As suas alterações ficam neste computador: você não pode editar este arquivo no Google Drive
conflict-cannot-delete = Restaurado: você não pode apagar este item no Google Drive
sync-started = { $email }: sincronizando…
# Inserted in file names, e.g. "report (conflict copy 2026-10-23 14-30).pdf".
conflict-copy-label = cópia em conflito { $date }
sync-conflict = Mantida a versão local, que foi alterada neste computador: { $path }
sync-skipped-shortcut = Atalho do Drive ignorado: { $path }
sync-skipped-locked = Ignorado, o proprietário não permite download: { $path }
sync-failed = Falhou: { $path }: { $error }

status-up-to-date = Atualizado
status-checked-ago = { $minutes ->
    [0] verificado agora
    [one] verificado há 1 minuto
   *[other] verificado há { $minutes } minutos
}
status-starting = Iniciando…
status-checking = Verificando { $email }…
status-syncing = Sincronizando { $email }: { $done } de { $total } arquivos
status-paused = Sincronização pausada
status-problem = Problema em { $email }: { $message }

notify-conflict-title = { $count ->
    [one] Um arquivo foi alterado em dois lugares
   *[other] { $count } arquivos foram alterados em dois lugares
}
notify-attention-title = { $count ->
    [one] 1 item precisa de atenção
   *[other] { $count } itens precisam de atenção
}
notify-problem-title = Não foi possível sincronizar { $email }
notify-mount-failed-title = Não foi possível abrir a pasta do Google Drive de { $email }
notify-upload-failed-title = Ainda não foi possível enviar “{ $name }”
notify-upload-offline = Sem conexão com o Google. O arquivo está salvo neste computador e será enviado quando a conexão voltar.
notify-and-more = { $list } e mais { $count }
notify-open = Abrir
notify-background-title = O Next GDrive continua sincronizando
notify-background-body = Abra-o de novo pelos seus aplicativos para vê-lo. Para parar de sincronizar, escolha Sair no menu dele.

# strftime syntax: https://docs.rs/jiff/latest/jiff/fmt/strtime/
date-format = %d/%m/%Y %H:%M
trash-restored = “{ $name }” foi restaurado em { $location }.
trash-restored-unknown = “{ $name }” foi restaurado.
trash-location-unknown = uma pasta que você não acessa mais

stream-pending = { $count ->
    [one] 1 arquivo gravado antes ainda não estava no Google Drive; enviando.
   *[other] { $count } arquivos gravados antes ainda não estavam no Google Drive; enviando.
}

kept-files-label = arquivos mantidos
mode-kept-files = Os arquivos que só existiam neste computador foram movidos para { $path }.

offline-complete = { $total }, neste computador
offline-progress = { $cached } de { $total } baixados
cache-usage = { $used } em uso, dos quais { $offline } disponíveis offline. Limite: { $limit } (arquivos offline não contam).
cache-cleared = { $freed } liberados. Os arquivos são baixados novamente ao serem abertos.

## CLI

cli-about = Sincronize suas contas do Google Drive com pastas locais.
cli-heading-usage = Uso:
cli-heading-commands = Comandos
cli-heading-arguments = Argumentos
cli-heading-options = Opções
cli-help = Mostrar ajuda
cli-version = Mostrar versão
cli-account-about = Gerenciar contas Google vinculadas
cli-account-list-about = Listar contas vinculadas
cli-account-remove-about = Desvincular uma conta (os arquivos locais são mantidos)
cli-account-remove-email = E-mail da conta a desvincular
cli-account-add-about = Vincular uma conta Google (abre o navegador para fazer login)
cli-account-status-about = Mostrar o uso de armazenamento das contas vinculadas
cli-account-status-email = Apenas esta conta (padrão: todas)
cli-account-add-open-url = Abra este endereço no navegador para fazer login:
cli-account-add-waiting = Aguardando o login…
cli-account-add-stream = Todo o Google Drive da conta aparece em { $path } (os arquivos são baixados quando abertos) enquanto o Next GDrive estiver rodando: o aplicativo, ou "nextgdrive daemon". Para copiar pastas escolhidas para este computador, execute "nextgdrive config mode { $email } mirror".
cli-account-list-empty = Nenhuma conta vinculada.
cli-config-about = Mostrar ou alterar configurações
cli-config-show-about = Mostrar as configurações atuais
cli-config-sync-root-about = Alterar a pasta que contém as contas sincronizadas
cli-config-sync-root-path = Nova pasta de sincronização
cli-sync-about = Escolher o que sincronizar
cli-sync-folders-about = Listar os drives, ou as subpastas de uma pasta, marcando as selecionadas com [x]
cli-sync-folders-folder = Id da pasta (padrão: listar os drives da conta)
cli-sync-select-about = Sincronizar uma pasta e tudo o que há dentro dela
cli-sync-deselect-about = Parar de sincronizar uma pasta
cli-sync-folder-id = Id da pasta ou do drive, como mostrado por "sync folders"
cli-account-email = E-mail da conta
cli-settings-sync-root = Pasta de sincronização: { $path }
cli-settings-selection = { $email }: { $count ->
    [0] nada selecionado
    [one] 1 pasta selecionada
   *[other] { $count } pastas selecionadas
}
cli-sync-root-changed = Pasta de sincronização alterada para { $path }. Os arquivos sincronizados foram movidos para lá.
cli-folder-selected = Pasta selecionada. Ela será baixada na próxima sincronização.
cli-folder-deselected = Pasta desmarcada. As cópias locais foram mantidas e não serão mais atualizadas.
cli-no-folders = Nenhuma subpasta.
cli-sync-run-about = Baixar as pastas selecionadas de uma ou de todas as contas
cli-sync-run-email = Apenas esta conta (padrão: todas)
cli-sync-nothing-selected = { $email }: nada selecionado. Escolha pastas com "nextgdrive sync select".
cli-sync-keep-local = Manter os arquivos baixados como arquivos comuns, sem atualizações
cli-sync-remove-local = Remover os arquivos baixados deste computador (eles continuam no Google Drive)
cli-folder-deselected-removed = Pasta desmarcada. { $removed ->
    [one] 1 item removido deste computador.
   *[other] { $removed } itens removidos deste computador.
}
cli-daemon-about = Manter as contas sincronizadas em primeiro plano, sem interface gráfica
cli-daemon-started = O Next GDrive está rodando e verifica o Google Drive a cada { $secs } segundos. Pressione Ctrl+C para parar.
cli-daemon-stopped = Next GDrive encerrado.
cli-status-about = Mostrar o que o Next GDrive está fazendo em segundo plano
cli-status-not-running = O Next GDrive não está rodando em segundo plano. Abra o aplicativo ou execute "nextgdrive daemon".
cli-sync-requested = Pedido enviado ao Next GDrive em segundo plano para sincronizar agora.
cli-daemon-already-running = O Next GDrive já está rodando em segundo plano (o aplicativo na bandeja do sistema, ou outro "nextgdrive daemon").
cli-sync-confirm-deletions = Enviar para a lixeira do Google Drive os arquivos apagados neste computador, mesmo que sejam muitos
cli-sync-restore-deletions = Baixar de novo os arquivos apagados neste computador em vez de mandá-los para a lixeira do Google Drive
cli-trash-about = Ver e restaurar itens da lixeira do Google Drive
cli-trash-list-about = Listar o que está na lixeira (guardado por 30 dias)
cli-trash-restore-about = Devolver um item para onde ele estava
cli-trash-item-id = Id do item, como mostrado por "trash list"
cli-trash-empty = A lixeira está vazia.
cli-trash-entry = { $name }  (em { $location })  [{ $id }]
cli-stream-about = Mostrar todo o Google Drive de uma conta numa pasta, baixando os arquivos só quando forem abertos
cli-stream-mountpoint = Pasta onde mostrar (criada se não existir; precisa estar vazia)
cli-stream-mounted = O Google Drive está disponível em { $path }. Pressione Ctrl+C para parar.
cli-stream-unmounted = Pasta do Google Drive fechada.
cli-config-mode-about = Espelhar as pastas selecionadas, ou transmitir todo o Drive (arquivos baixados ao abrir)
cli-config-mode-value = "mirror" (espelhar) ou "stream" (transmitir)
cli-mode-stream = { $email } agora transmite todo o Google Drive na pasta da conta.
cli-mode-mirror = { $email } agora espelha as pastas selecionadas. Escolha-as com "nextgdrive sync select".
cli-stream-already-mounted = { $email } já é transmitida na pasta da conta pelo Next GDrive em segundo plano.
cli-offline-about = Manter arquivos e pastas transmitidos neste computador, para usá-los sem internet
cli-offline-add-about = Deixar um arquivo ou pasta disponível offline
cli-offline-remove-about = Deixar de manter um arquivo ou pasta offline (continua no Google Drive)
cli-offline-list-about = Listar o que está disponível offline
cli-offline-path = Caminho dentro da pasta de uma conta transmitida, ex.: ~/GoogleDrive/voce@gmail.com/Meu Drive/Docs
cli-offline-added = “{ $name }” será mantido neste computador. O download acontece em segundo plano.
cli-offline-removed = “{ $name }” não é mais mantido offline.
cli-offline-empty = Nada está disponível offline.
cli-offline-outside = { $path } não está dentro da pasta de uma conta vinculada.
cli-offline-not-streamed = { $email } espelha as pastas, que estão sempre neste computador; o modo offline vale para contas transmitidas.
cli-cache-about = Gerencia o cache dos arquivos transmitidos
cli-cache-show-about = Mostra quanto espaço o cache usa
cli-cache-clear-about = Remove o conteúdo baixado, exceto o que está disponível offline (nada muda no Google Drive)
cli-cache-limit-about = Define quanto espaço o cache pode usar (arquivos offline não contam)
cli-cache-size = Tamanho, ex.: 5G ou 500M
cli-cache-invalid-size = não é um tamanho: use ex.: 5G, 500M ou 1,5G
cli-cache-limit-set = O cache agora pode usar até { $limit }.

## GUI

gui-accounts-title = Contas
gui-no-accounts-title = Nenhuma conta
gui-no-accounts-description = As contas Google vinculadas aparecerão aqui.
gui-load-error-title = Não foi possível carregar as contas
gui-remove-account = Desvincular conta
gui-remove-confirm-title = Desvincular { $email }?
gui-remove-confirm-body = A conta deixará de ser sincronizada. Os arquivos que já estão neste computador serão mantidos.
gui-cancel = Cancelar
gui-remove = Desvincular
gui-add-account = Adicionar conta
gui-add-waiting-title = Entrar com o Google
gui-add-waiting-body = Continue no navegador. Se ele não abriu, use o link abaixo.
gui-open-browser = Abrir página de login
gui-quota-loading = Verificando armazenamento…
gui-quota-error = Não foi possível verificar o armazenamento
gui-main-menu = Menu principal
gui-preferences = Preferências
gui-about = Sobre o Next GDrive
gui-quit = Sair
gui-about-comments = Seu Google Drive no Linux: sincronize pastas nos dois sentidos, ou transmita o Drive inteiro e baixe os arquivos só quando abri-los.
gui-about-contributors = Contribuidores do Next GDrive
gui-storage = Armazenamento
gui-sync-group = Sincronização
gui-folders = Pastas para sincronizar
gui-folders-count = { $count ->
    [0] Nada selecionado
    [one] 1 pasta selecionada
   *[other] { $count } pastas selecionadas
}
gui-folders-description = Tudo o que estiver dentro de uma pasta selecionada é baixado para este computador.
gui-folders-inherited = Sincronizada porque uma pasta acima dela está selecionada.
gui-no-subfolders = Nenhuma subpasta
gui-sync-now = Sincronizar agora
gui-sync-never = Ainda não sincronizado nesta sessão
gui-syncing = Sincronizando…
gui-report-conflicts = { $count ->
    [one] 1 item precisa de atenção
   *[other] { $count } itens precisam de atenção
}
gui-report-copies = { $count ->
    [one] 1 arquivo alterado nos dois lados, mantido como cópia em conflito
   *[other] { $count } arquivos alterados nos dois lados, mantidos como cópias em conflito
}
gui-report-failures = { $count ->
    [one] 1 item falhou
   *[other] { $count } itens falharam
}
gui-report-skipped = { $count ->
    [one] 1 item ignorado
   *[other] { $count } itens ignorados
}
gui-skipped-shortcut = Atalho do Drive
gui-skipped-locked = O proprietário não permite download
gui-open-folder = Abrir pasta
gui-sync-root = Pasta de sincronização
gui-sync-root-change = Alterar…
gui-sync-root-note = Cada conta ganha a sua própria pasta dentro dela. Ao alterá-la, os arquivos sincronizados são movidos.
gui-deselect-title = Parar de sincronizar “{ $name }”?
gui-deselect-body = Os arquivos baixados podem ser removidos deste computador, continuando disponíveis no Google Drive, ou mantidos como arquivos comuns que não serão mais atualizados. Arquivos que você alterou neste computador são sempre mantidos.
gui-deselect-keep = Manter arquivos
gui-deselect-remove = Remover arquivos
gui-deselect-removed = { $removed ->
    [one] 1 item removido deste computador
   *[other] { $removed } itens removidos deste computador
}
gui-deselect-kept = { $count ->
    [one] 1 arquivo mantido porque foi alterado neste computador
   *[other] { $count } arquivos mantidos porque foram alterados neste computador
}
gui-deselect-kept-files = Pasta desmarcada. Os arquivos foram mantidos e não serão mais atualizados.
gui-background-group = Segundo plano
gui-autostart = Iniciar com a sessão
gui-autostart-subtitle = Manter os arquivos sincronizados pela bandeja do sistema, sem abrir a janela
gui-autostart-reason = Manter seu Google Drive sincronizado desde que você entra na sessão
gui-autostart-failed = Não foi possível mudar o início com a sessão: { $details }
gui-host-elsewhere = Outro processo do Next GDrive (como "nextgdrive daemon") já está sincronizando em segundo plano.
tray-open = Abrir Next GDrive
tray-sync-now = Sincronizar agora
tray-pause = Pausar sincronização
tray-resume = Retomar sincronização
tray-quit = Sair
gui-deletions-title = { $count } arquivos apagados neste computador
gui-deletions-body = Mandá-los também para a lixeira do Google Drive, onde podem ser restaurados por 30 dias? Ou baixá-los de novo?
gui-deletions-restore = Restaurar arquivos
gui-deletions-trash = Mover para a lixeira
gui-sync-title = Sincronização
gui-shared-drives = Drives compartilhados
gui-shared-drives-description = Drives compartilhados com você pela sua equipe ou organização.
gui-notifications = Notificações
gui-notifications-subtitle = Avisar sobre conflitos e problemas na sincronização
gui-trash = Lixeira do Google Drive
gui-trash-subtitle = Restaurar itens apagados nos últimos 30 dias
gui-trash-empty-title = A lixeira está vazia
gui-trash-empty-description = Os itens apagados do Google Drive ficam aqui por 30 dias.
gui-trash-restore = Restaurar
gui-trash-entry = Em { $location }
gui-trash-entry-dated = Em { $location } · apagado em { $date }
gui-mode = Modo
gui-mode-mirror = Espelhar pastas selecionadas
gui-mode-stream = Transmitir todo o Drive
gui-mode-mirror-subtitle = As pastas escolhidas são copiadas para este computador e funcionam offline
gui-mode-stream-subtitle = Tudo é mostrado; os arquivos são baixados quando abertos
gui-mode-stream-title = Transmitir todo o Drive?
gui-mode-stream-body = A pasta da conta vai mostrar todo o seu Google Drive, baixando os arquivos só quando forem abertos. As cópias baixadas são removidas deste computador (elas continuam no Google Drive e aparecem de novo na pasta). Arquivos que só existem neste computador são movidos para uma pasta separada, nunca apagados.
gui-mode-stream-action = Transmitir
gui-mode-mirror-title = Espelhar pastas selecionadas?
gui-mode-mirror-body = A pasta da conta vai guardar cópias das pastas que você escolher, sincronizadas e disponíveis offline. Escolha-as em Pastas para sincronizar.
gui-mode-mirror-action = Espelhar
gui-mode-switched = Modo alterado.
gui-offline = Disponível offline
gui-offline-subtitle = Arquivos e pastas mantidos neste computador, para usar sem internet
gui-offline-description = Eles são baixados por inteiro e mantidos atualizados. O resto só é baixado quando aberto.
gui-offline-empty = Nada ainda. Adicione arquivos ou pastas com os botões acima.
gui-offline-add-file = Adicionar um arquivo
gui-offline-add-folder = Adicionar uma pasta
gui-offline-remove = Deixar de manter offline
gui-cache-group = Arquivos Transmitidos
gui-cache-description = Contas no modo Transmitir guardam em cache o que você abre, para abrir mais rápido da próxima vez.
gui-cache-usage = Espaço em Uso
gui-cache-calculating = Calculando…
gui-cache-limit = Limite do Cache
gui-cache-limit-subtitle = Acima dele, o conteúdo mais antigo é removido; arquivos offline não contam
gui-cache-clear = Limpar Cache
gui-cache-clear-subtitle = Libera o espaço; arquivos offline são mantidos
gui-cache-clear-action = Limpar
gui-cache-clear-title = Limpar o cache?
gui-cache-clear-body = O conteúdo baixado é removido deste computador, exceto os arquivos disponíveis offline. Nada muda no Google Drive; os arquivos são baixados novamente ao serem abertos.

## Errors

error-account-not-found = Nenhuma conta com o e-mail { $email }.
error-invalid-email = Endereço de e-mail inválido: { $email }
error-storage = Não foi possível acessar os dados armazenados: { $details }
error-no-config-dir = Não foi possível determinar o diretório de configuração ($HOME está definido?).
error-missing-credentials = Não há credenciais salvas para { $email }. Adicione a conta novamente.
error-auth = Falha no login: { $details }
error-credentials = Não foi possível acessar o chaveiro do sistema: { $details }
error-drive = Falha na requisição ao Google Drive: { $details }
error-offline = Não foi possível conectar ao Google. Verifique sua conexão com a internet.
error-oauth-client-missing = O cliente OAuth do Google não está configurado. Salve o arquivo JSON baixado do Google Cloud Console como { $path }, ou defina { $id_var } e { $secret_var }.
error-oauth-client-unreadable = Não foi possível ler o arquivo do cliente OAuth { $path }: { $details }
error-invalid-sync-root = A pasta de sincronização precisa ser um caminho absoluto: { $path }
error-not-a-folder = Não é uma pasta: { $id }
error-sync-in-progress = Esta conta já está sendo sincronizada, por este ou por outro processo do Next GDrive.
error-dbus = Não foi possível usar o barramento da sessão (D-Bus): { $details }
error-local-folder-missing = A pasta sincronizada { $path } não foi encontrada (um disco desmontado?). Nada foi alterado no Google Drive; a sincronização continua quando a pasta voltar.
error-mass-deletion = { $count } arquivos foram apagados neste computador. Confirme antes de eles irem para a lixeira do Google Drive, ou restaure-os.
error-folder-exists = Já existe uma pasta em { $path }. Escolha outro local, ou mova ou remova essa pasta antes.
error-mount = Não foi possível mostrar o Google Drive em { $path }: { $details }
error-pending-uploads = { $count ->
    [one] 1 arquivo gravado na pasta transmitida ainda não está no Google Drive. Tente de novo depois que ele for enviado.
   *[other] { $count } arquivos gravados na pasta transmitida ainda não estão no Google Drive. Tente de novo depois que forem enviados.
}
error-mount-not-empty = A pasta { $path } não está vazia, então o Google Drive transmitido não pode ser mostrado nela. Mova o conteúdo dela para outro lugar.

//! The app's words in Portuguese, English and Spanish.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Pt,
    En,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Pt, Lang::En, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Pt => "pt",
            Lang::En => "en",
            Lang::Es => "es",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.to_ascii_lowercase();
        if code.starts_with("pt") {
            Some(Lang::Pt)
        } else if code.starts_with("es") {
            Some(Lang::Es)
        } else if code.starts_with("en") {
            Some(Lang::En)
        } else {
            None
        }
    }

    /// The language the computer is set to, or English.
    pub fn system() -> Self {
        sys_locale::get_locale()
            .and_then(|l| Lang::from_code(&l))
            .unwrap_or(Lang::En)
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Pt => "Português",
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }
}

/// (key, Portuguese, English, Spanish)
const STRINGS: &[(&str, &str, &str, &str)] = &[
    ("library", "Biblioteca", "Library", "Biblioteca"),
    ("explore", "Explorar", "Explore", "Explorar"),
    ("sounds", "Sons", "Sounds", "Sonidos"),
    ("packs", "Packs", "Packs", "Packs"),
    (
        "your_library",
        "Sua biblioteca",
        "Your library",
        "Tu biblioteca",
    ),
    ("filters", "Filtros", "Filters", "Filtros"),
    ("instruments", "Instrumentos", "Instruments", "Instrumentos"),
    ("genres", "Gêneros", "Genres", "Géneros"),
    ("clear", "Limpar", "Clear", "Borrar"),
    ("back", "Voltar", "Back", "Atrás"),
    ("forward", "Avançar", "Forward", "Adelante"),
    ("pack", "Pack", "Pack", "Pack"),
    ("play", "Tocar", "Play", "Reproducir"),
    (
        "packs_hint",
        "Cada pasta da sua biblioteca vira um pack. A capa é a imagem que veio junto.",
        "Each folder in your library is a pack. The cover is the image that came with it.",
        "Cada carpeta de tu biblioteca es un pack. La portada es la imagen que venía con él.",
    ),
    (
        "no_packs",
        "Nenhum pack com esse nome.",
        "No pack by that name.",
        "Ningún pack con ese nombre.",
    ),
    (
        "all_samples",
        "Todos os samples",
        "All samples",
        "Todos los samples",
    ),
    ("favorites", "Favoritos", "Favorites", "Favoritos"),
    (
        "recent",
        "Adicionados agora",
        "Recently added",
        "Añadidos recientemente",
    ),
    ("duplicates", "Duplicados", "Duplicates", "Duplicados"),
    ("folders", "Pastas", "Folders", "Carpetas"),
    (
        "add_folder",
        "Adicionar pasta",
        "Add folder",
        "Añadir carpeta",
    ),
    ("collections", "Coleções", "Collections", "Colecciones"),
    (
        "new_collection",
        "Nova coleção",
        "New collection",
        "Nueva colección",
    ),
    (
        "collection_name",
        "Nome da coleção",
        "Collection name",
        "Nombre de la colección",
    ),
    (
        "search",
        "Buscar por nome, pasta, instrumento…",
        "Search name, folder, instrument…",
        "Buscar por nombre, carpeta, instrumento…",
    ),
    (
        "search_sound",
        "Descreva o som: kick escuro e seco…",
        "Describe the sound: dark dry kick…",
        "Describe el sonido: kick oscuro y seco…",
    ),
    (
        "by_sound",
        "Buscar pelo som",
        "Search by sound",
        "Buscar por sonido",
    ),
    ("all", "Todos", "All", "Todos"),
    ("loops", "Loops", "Loops", "Loops"),
    ("one_shots", "One shots", "One shots", "One shots"),
    ("instrument", "Instrumento", "Instrument", "Instrumento"),
    ("genre", "Gênero", "Genre", "Género"),
    ("key", "Tom", "Key", "Tonalidad"),
    (
        "compatible",
        "Tons compatíveis",
        "Compatible keys",
        "Tonos compatibles",
    ),
    ("minor", "menor", "minor", "menor"),
    ("major", "maior", "major", "mayor"),
    ("any", "Qualquer", "Any", "Cualquiera"),
    (
        "clear_filters",
        "Limpar filtros",
        "Clear filters",
        "Borrar filtros",
    ),
    ("sort", "Ordem", "Sort", "Orden"),
    ("sort_folder", "Pasta", "Folder", "Carpeta"),
    ("sort_name", "Nome", "Name", "Nombre"),
    ("sort_bpm", "BPM", "BPM", "BPM"),
    ("sort_key", "Tom", "Key", "Tono"),
    ("sort_duration", "Duração", "Length", "Duración"),
    ("sort_recent", "Mais novos", "Newest", "Más nuevos"),
    ("sort_kind", "Tipo", "Type", "Tipo"),
    ("sort_random", "Aleatório", "Random", "Aleatorio"),
    ("sort_by", "Ordenar", "Sort by", "Ordenar"),
    ("ascending", "Crescente", "Ascending", "Ascendente"),
    ("descending", "Decrescente", "Descending", "Descendente"),
    ("of", "de", "of", "de"),
    ("range", "Faixa", "Range", "Rango"),
    ("exact", "Exato", "Exact", "Exacto"),
    ("from", "De", "From", "Desde"),
    ("to", "Até", "To", "Hasta"),
    (
        "half_double",
        "Também metade e dobro",
        "Also half and double",
        "También mitad y doble",
    ),
    ("show_more", "Ver mais", "Show more", "Ver más"),
    ("show_less", "Ver menos", "Show less", "Ver menos"),
    ("about", "Sobre", "About", "Acerca de"),
    ("remove", "Tirar", "Remove", "Quitar"),
    ("cancel", "Cancelar", "Cancel", "Cancelar"),
    (
        "no_collections",
        "Junte samples numa coleção com o botão +.",
        "Gather samples in a collection with the + button.",
        "Junta samples en una colección con el botón +.",
    ),
    ("analyzed", "Analisadas", "Analyzed", "Analizadas"),
    (
        "heard_by_ai",
        "Ouvidas pela IA",
        "Heard by the AI",
        "Escuchadas por la IA",
    ),
    (
        "usable_now",
        "Já dá pra buscar e tocar.",
        "You can already search and play.",
        "Ya puedes buscar y reproducir.",
    ),
    ("reading", "Lendo", "Reading", "Leyendo"),
    ("general", "Geral", "General", "General"),
    ("ai_model", "Modelo de IA", "AI model", "Modelo de IA"),
    ("shortcuts_title", "Atalhos", "Shortcuts", "Atajos"),
    ("connected", "Ligada", "Connected", "Conectada"),
    ("disconnected", "Desligada", "Disconnected", "Desconectada"),
    (
        "rescan_all",
        "Ler tudo de novo",
        "Read everything again",
        "Leer todo de nuevo",
    ),
    ("col_path", "Pasta", "Folder", "Carpeta"),
    ("col_samples", "Samples", "Samples", "Samples"),
    ("col_state", "Estado", "State", "Estado"),
    (
        "library_hint",
        "As pastas onde o Soundcrate procura samples. Uma pasta num disco desligado volta sozinha quando o disco aparece.",
        "The folders where Soundcrate looks for samples. A folder on a disk that is unplugged comes back on its own when the disk does.",
        "Las carpetas donde Soundcrate busca samples. Una carpeta en un disco desconectado vuelve sola cuando aparece el disco.",
    ),
    (
        "language_hint",
        "O idioma das telas do app.",
        "The language of the app's screens.",
        "El idioma de las pantallas de la app.",
    ),
    (
        "key_names",
        "Nome dos tons",
        "Key names",
        "Nombre de los tonos",
    ),
    (
        "key_names_hint",
        "Como os tons aparecem na lista e nos filtros.",
        "How keys show in the list and the filters.",
        "Cómo aparecen los tonos en la lista y los filtros.",
    ),
    ("sharps", "Sustenido (C#)", "Sharps (C#)", "Sostenido (C#)"),
    ("flats", "Bemol (Db)", "Flats (Db)", "Bemol (Db)"),
    (
        "project_hint",
        "Com o BPM e o tom do projeto, o Soundcrate ajusta o sample antes de você arrastar pro DAW.",
        "With the project's BPM and key, Soundcrate fits the sample before you drag it into your DAW.",
        "Con el BPM y el tono del proyecto, Soundcrate ajusta el sample antes de que lo arrastres al DAW.",
    ),
    (
        "model_hint",
        "O modelo ouve cada sample no seu computador pra achar sons parecidos e buscar pelo som. Nada sai da sua máquina.",
        "The model listens to each sample on your computer to find similar sounds and search by sound. Nothing leaves your machine.",
        "El modelo escucha cada sample en tu computadora para encontrar sonidos parecidos y buscar por sonido. Nada sale de tu máquina.",
    ),
    (
        "sc_move",
        "Andar na lista",
        "Move in the list",
        "Moverse en la lista",
    ),
    (
        "sc_play",
        "Tocar, pausar e continuar",
        "Play, pause and go on",
        "Reproducir, pausar y seguir",
    ),
    (
        "sc_seek",
        "Voltar ou avançar 2 segundos",
        "Back or forward 2 seconds",
        "Atrás o adelante 2 segundos",
    ),
    (
        "sc_page",
        "Descer ou subir 10 samples",
        "Move 10 samples down or up",
        "Bajar o subir 10 samples",
    ),
    (
        "sc_ends",
        "Primeiro ou último sample",
        "First or last sample",
        "Primer o último sample",
    ),
    (
        "sc_pick",
        "Com um clique, escolher vários samples",
        "With a click, pick several samples",
        "Con un clic, elegir varios samples",
    ),
    ("sc_fav", "Favoritar", "Favorite", "Marcar favorito"),
    (
        "sc_similar",
        "Achar parecidos",
        "Find similar",
        "Buscar parecidos",
    ),
    (
        "sc_search",
        "Ir pra busca",
        "Go to search",
        "Ir a la búsqueda",
    ),
    (
        "sc_escape",
        "Fechar ou voltar",
        "Close or go back",
        "Cerrar o volver",
    ),
    ("space", "Espaço", "Space", "Espacio"),
    (
        "about_text",
        "Navegador e organizador dos seus samples, feito pra quem tem muitos. Lê suas pastas, descobre BPM, tom e instrumento, e acha sons parecidos com uma IA que roda no seu computador.",
        "A browser and organizer for your samples, made for people who have a lot of them. It reads your folders, works out BPM, key and instrument, and finds similar sounds with an AI that runs on your computer.",
        "Navegador y organizador de tus samples, hecho para quien tiene muchos. Lee tus carpetas, descubre BPM, tono e instrumento, y encuentra sonidos parecidos con una IA que corre en tu computadora.",
    ),
    (
        "see_on_github",
        "Ver no GitHub",
        "See on GitHub",
        "Ver en GitHub",
    ),
    (
        "check_updates",
        "Procurar atualização",
        "Check for updates",
        "Buscar actualización",
    ),
    (
        "report_problem",
        "Relatar um problema",
        "Report a problem",
        "Reportar un problema",
    ),
    ("credits", "Feito com", "Made with", "Hecho con"),
    ("license", "Licença MIT", "MIT License", "Licencia MIT"),
    ("col_name", "Nome", "Name", "Nombre"),
    ("col_type", "Tipo", "Type", "Tipo"),
    ("col_len", "Duração", "Length", "Duración"),
    ("col_bpm_key", "BPM e tom", "BPM and key", "BPM y tono"),
    ("loop", "Loop", "Loop", "Loop"),
    ("one_shot", "One shot", "One shot", "One shot"),
    ("oneshot", "One shot", "One shot", "One shot"),
    (
        "similar",
        "Sons parecidos",
        "Similar sounds",
        "Sonidos parecidos",
    ),
    ("similar_to", "Parecidos com", "Similar to", "Parecidos a"),
    ("sound_like", "Soa como", "Sounds like", "Suena como"),
    ("close", "Fechar", "Close", "Cerrar"),
    ("favorite", "Favoritar", "Favorite", "Favorito"),
    (
        "unfavorite",
        "Tirar dos favoritos",
        "Remove favorite",
        "Quitar de favoritos",
    ),
    (
        "show_in_folder",
        "Mostrar na pasta",
        "Show in folder",
        "Mostrar en carpeta",
    ),
    ("fix", "Corrigir", "Fix", "Corregir"),
    (
        "reset",
        "Voltar ao automático",
        "Back to automatic",
        "Volver a automático",
    ),
    ("src_name", "pelo nome", "from name", "por el nombre"),
    ("src_user", "você", "you", "tú"),
    ("src_ai", "IA", "AI", "IA"),
    ("src_dsp", "pela análise", "from audio", "por el análisis"),
    ("unknown", "?", "?", "?"),
    ("settings", "Ajustes", "Settings", "Ajustes"),
    ("language", "Idioma", "Language", "Idioma"),
    ("project", "Projeto", "Project", "Proyecto"),
    (
        "project_bpm",
        "BPM do projeto",
        "Project BPM",
        "BPM del proyecto",
    ),
    (
        "project_key",
        "Tom do projeto",
        "Project key",
        "Tono del proyecto",
    ),
    (
        "match_project",
        "Tocar no tom e BPM do projeto",
        "Play in project key and BPM",
        "Tocar en tono y BPM del proyecto",
    ),
    ("match_short", "No projeto", "In project", "En proyecto"),
    (
        "models",
        "Modelo de IA (sons parecidos)",
        "AI model (similar sounds)",
        "Modelo de IA (sonidos parecidos)",
    ),
    (
        "models_missing",
        "Modelo não encontrado. Escolha a pasta com clap_audio.onnx.",
        "Model not found. Choose the folder with clap_audio.onnx.",
        "Modelo no encontrado. Elige la carpeta con clap_audio.onnx.",
    ),
    (
        "models_downloading",
        "Baixando o modelo de IA",
        "Downloading the AI model",
        "Descargando el modelo de IA",
    ),
    (
        "models_download_failed",
        "O download do modelo não terminou. Confira a internet e tente de novo",
        "The model download didn't finish. Check the internet and try again",
        "La descarga del modelo no terminó. Revisa internet e inténtalo de nuevo",
    ),
    (
        "models_retry",
        "Tentar de novo",
        "Try again",
        "Intentar de nuevo",
    ),
    (
        "models_loading",
        "Carregando o modelo…",
        "Loading the model…",
        "Cargando el modelo…",
    ),
    (
        "models_ready",
        "Modelo pronto",
        "Model ready",
        "Modelo listo",
    ),
    (
        "models_failed",
        "O modelo não abriu",
        "The model didn't open",
        "El modelo no abrió",
    ),
    (
        "choose_models",
        "Escolher pasta do modelo",
        "Choose model folder",
        "Elegir carpeta del modelo",
    ),
    (
        "text_missing",
        "A busca por frase precisa de clap_text.onnx e tokenizer.json na pasta do modelo.",
        "Phrase search needs clap_text.onnx and tokenizer.json in the model folder.",
        "La búsqueda por frase necesita clap_text.onnx y tokenizer.json en la carpeta del modelo.",
    ),
    ("analysis", "Análise", "Analysis", "Análisis"),
    ("analyzing", "Analisando", "Analyzing", "Analizando"),
    ("listening", "IA ouvindo", "AI listening", "IA escuchando"),
    ("pause", "Pausar", "Pause", "Pausar"),
    ("resume", "Continuar", "Resume", "Continuar"),
    ("paused", "pausado", "paused", "en pausa"),
    (
        "all_done",
        "Tudo analisado",
        "Everything analyzed",
        "Todo analizado",
    ),
    (
        "clean_missing",
        "Esquecer arquivos que sumiram",
        "Forget files that are gone",
        "Olvidar archivos que ya no están",
    ),
    (
        "remove_folder",
        "Tirar pasta da biblioteca",
        "Remove folder from library",
        "Quitar carpeta de la biblioteca",
    ),
    ("offline", "desconectada", "offline", "desconectada"),
    (
        "empty_title",
        "Adicione a pasta onde ficam seus samples",
        "Add the folder where your samples live",
        "Añade la carpeta donde están tus samples",
    ),
    (
        "empty_body",
        "O Soundcrate lê os nomes, mede cada som e deixa tudo pronto pra buscar. Nada sai do seu computador.",
        "Soundcrate reads the names, measures every sound and gets it all ready to search. Nothing leaves your computer.",
        "Soundcrate lee los nombres, mide cada sonido y deja todo listo para buscar. Nada sale de tu computadora.",
    ),
    (
        "no_results",
        "Nada encontrado com esses filtros.",
        "Nothing matches these filters.",
        "Nada coincide con estos filtros.",
    ),
    (
        "drop_hint",
        "Solte um áudio aqui pra achar parecidos, ou uma pasta pra adicionar.",
        "Drop audio here to find similar sounds, or a folder to add it.",
        "Suelta un audio aquí para buscar parecidos, o una carpeta para añadirla.",
    ),
    (
        "drag_hint",
        "Clique pra ouvir. Arraste pra DAW.",
        "Click to listen. Drag into your DAW.",
        "Haz clic para escuchar. Arrastra al DAW.",
    ),
    (
        "drag_segment",
        "Arrastar trecho",
        "Drag selection",
        "Arrastrar fragmento",
    ),
    (
        "drag_adjusted",
        "Arrastar versão no projeto",
        "Drag project version",
        "Arrastrar versión del proyecto",
    ),
    (
        "select_hint",
        "Arraste na forma de onda pra escolher um trecho.",
        "Drag across the waveform to pick a section.",
        "Arrastra sobre la onda para elegir un fragmento.",
    ),
    ("samples", "samples", "samples", "samples"),
    ("sample", "sample", "sample", "sample"),
    ("found", "encontrados", "found", "encontrados"),
    (
        "scanning",
        "Procurando samples em",
        "Looking for samples in",
        "Buscando samples en",
    ),
    ("scan_done", "pronto", "done", "listo"),
    (
        "remove_folder_q",
        "Tirar da biblioteca a pasta",
        "Remove from the library the folder",
        "¿Quitar de la biblioteca la carpeta",
    ),
    (
        "remove_folder_detail",
        "Os samples dela saem do Soundcrate, com favoritos, coleções e análise. Nenhum arquivo é apagado do disco.",
        "Its samples leave Soundcrate, with their favorites, collections and analysis. No file is deleted from the disk.",
        "Sus samples salen de Soundcrate, con favoritos, colecciones y análisis. No se borra ningún archivo del disco.",
    ),
    (
        "models_stop",
        "Parar download",
        "Stop download",
        "Parar descarga",
    ),
    (
        "models_continue",
        "Continuar download",
        "Continue download",
        "Seguir descarga",
    ),
    (
        "models_stopped",
        "Download do modelo parado em",
        "Model download stopped at",
        "Descarga del modelo parada en",
    ),
    (
        "text_downloading",
        "Baixando o modelo de texto (busca por frase e rótulos)",
        "Downloading the text model (phrase search and labels)",
        "Descargando el modelo de texto (búsqueda por frase y etiquetas)",
    ),
    (
        "text_stopped",
        "Download do modelo de texto parado em",
        "Text model download stopped at",
        "Descarga del modelo de texto parada en",
    ),
    (
        "text_failed",
        "O modelo de texto não baixou",
        "The text model didn't download",
        "El modelo de texto no se descargó",
    ),
    (
        "text_ready",
        "Modelo de texto pronto",
        "Text model ready",
        "Modelo de texto listo",
    ),
    ("picked", "selecionados", "selected", "seleccionados"),
    (
        "autoplay",
        "Tocar ao selecionar",
        "Play on select",
        "Reproducir al seleccionar",
    ),
    (
        "autoplay_hint",
        "Toca o sample quando você clica nele ou anda com as setas. Espaço pausa e continua, ← e → andam 2 segundos.",
        "Plays a sample when you click it or move to it with the arrows. Space pauses and goes on, ← and → move 2 seconds.",
        "Reproduce el sample al hacer clic o moverte con las flechas. Espacio pausa y sigue, ← y → mueven 2 segundos.",
    ),
    (
        "folder_inside",
        "Essa pasta já está na biblioteca, dentro de",
        "This folder is already in the library, inside",
        "Esta carpeta ya está en la biblioteca, dentro de",
    ),
    (
        "folder_holds",
        "Essa pasta contém uma que já está na biblioteca:",
        "This folder holds one that's already in the library:",
        "Esta carpeta contiene una que ya está en la biblioteca:",
    ),
    (
        "removing_folder",
        "Tirando a pasta da biblioteca…",
        "Removing the folder from the library…",
        "Quitando la carpeta de la biblioteca…",
    ),
    (
        "cleaning_up",
        "Limpando samples que sumiram…",
        "Clearing samples that are gone…",
        "Limpiando samples que ya no están…",
    ),
    (
        "looking",
        "Procurando samples",
        "Looking for samples",
        "Buscando samples",
    ),
    ("new_files", "novos", "new", "nuevos"),
    ("playing", "Tocando", "Playing", "Reproduciendo"),
    (
        "cant_play",
        "Não consegui tocar",
        "Couldn't play",
        "No pude reproducir",
    ),
    (
        "dropped",
        "foi solto em outro app.",
        "was dropped in another app.",
        "se soltó en otra app.",
    ),
    (
        "drag_cancelled",
        "Arrastar foi cancelado.",
        "Drag cancelled.",
        "Arrastre cancelado.",
    ),
    (
        "cant_drag",
        "Não deu pra arrastar",
        "Couldn't drag",
        "No se pudo arrastrar",
    ),
    (
        "linux_drag",
        "Arrastar pra fora ainda não funciona no Linux. O caminho foi copiado.",
        "Dragging out doesn't work on Linux yet. The path was copied.",
        "Arrastrar aún no funciona en Linux. Se copió la ruta.",
    ),
    (
        "need_model",
        "Sons parecidos precisam do modelo de IA. Veja em Ajustes.",
        "Similar sounds need the AI model. See Settings.",
        "Los sonidos parecidos necesitan el modelo de IA. Ve a Ajustes.",
    ),
    (
        "hearing",
        "Ouvindo pra achar parecidos com",
        "Listening to find sounds like",
        "Escuchando para encontrar parecidos a",
    ),
    (
        "cant_hear",
        "Não deu pra ouvir esse arquivo.",
        "This file couldn't be heard.",
        "No se pudo escuchar este archivo.",
    ),
    (
        "in_collections",
        "Nas coleções",
        "In collections",
        "En colecciones",
    ),
    ("loudness", "Volume", "Loudness", "Volumen"),
    ("brightness", "Brilho", "Brightness", "Brillo"),
    ("note", "Nota", "Note", "Nota"),
    ("confidence", "certeza", "confidence", "certeza"),
    (
        "shortcuts",
        "↑↓ navegar · espaço tocar · F favoritar · S parecidos · ⌘/Ctrl+F buscar",
        "↑↓ move · space play · F favorite · S similar · ⌘/Ctrl+F search",
        "↑↓ mover · espacio tocar · F favorito · S parecidos · ⌘/Ctrl+F buscar",
    ),
    ("version", "Versão", "Version", "Versión"),
    ("bpm_any", "Qualquer BPM", "Any BPM", "Cualquier BPM"),
    ("none", "Nenhum", "None", "Ninguno"),
    (
        "menu_about",
        "Sobre o Soundcrate",
        "About Soundcrate",
        "Acerca de Soundcrate",
    ),
    (
        "menu_updates",
        "Procurar atualizações…",
        "Check for updates…",
        "Buscar actualizaciones…",
    ),
    ("menu_settings", "Ajustes…", "Settings…", "Ajustes…"),
    (
        "menu_hide",
        "Ocultar Soundcrate",
        "Hide Soundcrate",
        "Ocultar Soundcrate",
    ),
    (
        "menu_hide_others",
        "Ocultar outros",
        "Hide others",
        "Ocultar otros",
    ),
    ("menu_show_all", "Mostrar tudo", "Show all", "Mostrar todo"),
    (
        "menu_quit",
        "Sair do Soundcrate",
        "Quit Soundcrate",
        "Salir de Soundcrate",
    ),
    ("menu_file", "Arquivo", "File", "Archivo"),
    (
        "menu_add_folder",
        "Adicionar pasta…",
        "Add folder…",
        "Añadir carpeta…",
    ),
    (
        "menu_new_collection",
        "Nova coleção",
        "New collection",
        "Nueva colección",
    ),
    ("copy_path", "Copiar caminho", "Copy path", "Copiar ruta"),
    (
        "show_in_finder",
        "Mostrar no Finder",
        "Show in Finder",
        "Mostrar en Finder",
    ),
    ("menu_view", "Ver", "View", "Ver"),
    ("theme", "Tema", "Theme", "Tema"),
    ("theme_system", "Sistema", "System", "Sistema"),
    ("theme_light", "Claro", "Light", "Claro"),
    ("theme_dark", "Escuro", "Dark", "Oscuro"),
    (
        "theme_hint",
        "Sistema segue o modo claro ou escuro do computador.",
        "System follows your computer's light or dark mode.",
        "Sistema sigue el modo claro u oscuro del ordenador.",
    ),
    ("menu_play", "Tocar", "Play", "Reproducir"),
    (
        "menu_play_pause",
        "Tocar ou pausar",
        "Play or pause",
        "Reproducir o pausar",
    ),
    ("menu_next", "Próximo", "Next", "Siguiente"),
    ("menu_previous", "Anterior", "Previous", "Anterior"),
    (
        "menu_volume_up",
        "Aumentar volume",
        "Volume up",
        "Subir volumen",
    ),
    (
        "menu_volume_down",
        "Diminuir volume",
        "Volume down",
        "Bajar volumen",
    ),
    (
        "list_size",
        "Tamanho da lista",
        "List size",
        "Tamaño de la lista",
    ),
    ("list_normal", "Normal", "Normal", "Normal"),
    ("list_compact", "Compacta", "Compact", "Compacta"),
    (
        "list_size_hint",
        "A compacta mostra mais sons de uma vez.",
        "Compact shows more sounds at once.",
        "La compacta muestra más sonidos a la vez.",
    ),
    (
        "pace",
        "Ritmo da análise",
        "Analysis pace",
        "Ritmo del análisis",
    ),
    ("pace_light", "Leve", "Light", "Ligero"),
    ("pace_fast", "Rápida", "Fast", "Rápido"),
    (
        "pace_hint",
        "Leve deixa o computador livre pra você trabalhar. Rápida termina antes e usa mais o processador.",
        "Light leaves your computer free while you work. Fast finishes sooner and uses more of the processor.",
        "Ligero deja el ordenador libre mientras trabajas. Rápido termina antes y usa más el procesador.",
    ),
    (
        "battery_pause",
        "Pausar quando estiver na bateria",
        "Pause while on battery",
        "Pausar cuando use la batería",
    ),
    (
        "disk_space",
        "Espaço no disco",
        "Disk space",
        "Espacio en disco",
    ),
    (
        "disk_hint",
        "Os seus sons ficam onde estão. O Soundcrate só guarda o que descobriu sobre eles.",
        "Your sounds stay where they are. Soundcrate only keeps what it learned about them.",
        "Tus sonidos se quedan donde están. Soundcrate solo guarda lo que aprendió de ellos.",
    ),
    (
        "disk_data",
        "Biblioteca, ondas e capas",
        "Library, waveforms and covers",
        "Biblioteca, ondas y portadas",
    ),
    ("measuring", "Medindo…", "Measuring…", "Midiendo…"),
    (
        "on_battery",
        "Pausado na bateria",
        "Paused on battery",
        "En pausa con batería",
    ),
    ("more", "Mais", "More", "Más"),
    (
        "this_sound_is",
        "Este som é",
        "This sound is",
        "Este sonido es",
    ),
    (
        "add_to_collection",
        "Adicionar à coleção",
        "Add to collection",
        "Añadir a colección",
    ),
    (
        "no_collections_yet",
        "Nenhuma coleção ainda",
        "No collections yet",
        "Aún no hay colecciones",
    ),
    (
        "play_pack",
        "Tocar o pack",
        "Play the pack",
        "Reproducir el pack",
    ),
    ("volume", "Volume", "Volume", "Volumen"),
    (
        "all_types",
        "One shots e loops",
        "One shots and loops",
        "One shots y loops",
    ),
    ("check_now", "Procurar agora", "Check now", "Buscar ahora"),
    ("updates", "Atualizações", "Updates", "Actualizaciones"),
    ("auto_value", "Automático", "Automatic", "Automático"),
];

/// "Show in Finder" on a Mac, "Show in folder" elsewhere.
pub fn reveal_text(lang: Lang) -> &'static str {
    t(
        lang,
        if cfg!(target_os = "macos") {
            "show_in_finder"
        } else {
            "show_in_folder"
        },
    )
}

/// A whole number with the separator people expect: 120.500 in Portuguese
/// and Spanish, 120,500 in English.
pub fn num(lang: Lang, n: i64) -> String {
    let sep = if lang == Lang::En { ',' } else { '.' };
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    if n < 0 {
        out.insert(0, '-');
    }
    out
}

pub fn t(lang: Lang, key: &str) -> &'static str {
    match STRINGS.iter().find(|s| s.0 == key) {
        Some((_, pt, en, es)) => match lang {
            Lang::Pt => pt,
            Lang::En => en,
            Lang::Es => es,
        },
        None => "…",
    }
}

/// (id, Portuguese, English, Spanish) for instruments and genres.
const LABELS: &[(&str, &str, &str, &str)] = &[
    ("808", "808", "808", "808"),
    ("kick", "Kick", "Kick", "Bombo"),
    ("snare", "Caixa", "Snare", "Caja"),
    ("clap", "Palma", "Clap", "Palmada"),
    ("hat", "Chimbal", "Hi hat", "Hi hat"),
    ("hat_open", "Chimbal aberto", "Open hat", "Hi hat abierto"),
    (
        "hat_closed",
        "Chimbal fechado",
        "Closed hat",
        "Hi hat cerrado",
    ),
    ("cymbal", "Prato", "Cymbal", "Platillo"),
    ("tom", "Tom", "Tom", "Tom"),
    ("rim", "Aro", "Rim", "Aro"),
    ("shaker", "Shaker", "Shaker", "Shaker"),
    ("perc", "Percussão", "Percussion", "Percusión"),
    ("bass", "Baixo", "Bass", "Bajo"),
    ("keys", "Teclado", "Keys", "Teclado"),
    ("pad", "Pad", "Pad", "Pad"),
    ("lead", "Lead", "Lead", "Lead"),
    ("pluck", "Pluck", "Pluck", "Pluck"),
    ("arp", "Arpejo", "Arp", "Arpegio"),
    ("guitar", "Guitarra", "Guitar", "Guitarra"),
    ("strings", "Cordas", "Strings", "Cuerdas"),
    ("brass", "Metais", "Brass", "Metales"),
    ("vocal", "Voz", "Vocal", "Voz"),
    ("riser", "Riser", "Riser", "Riser"),
    ("impact", "Impacto", "Impact", "Impacto"),
    ("fx", "Efeito", "FX", "Efecto"),
    ("synth", "Synth", "Synth", "Synth"),
    ("melody", "Melodia", "Melody", "Melodía"),
    ("drums", "Bateria", "Drums", "Batería"),
    ("funk_br", "Funk BR", "Brazilian funk", "Funk brasileño"),
    ("trap", "Trap", "Trap", "Trap"),
    ("drill", "Drill", "Drill", "Drill"),
    ("phonk", "Phonk", "Phonk", "Phonk"),
    ("dnb", "Drum and bass", "Drum and bass", "Drum and bass"),
    ("dubstep", "Dubstep", "Dubstep", "Dubstep"),
    ("future_bass", "Future bass", "Future bass", "Future bass"),
    ("house", "House", "House", "House"),
    ("techno", "Techno", "Techno", "Techno"),
    ("trance", "Trance", "Trance", "Trance"),
    ("lofi", "Lo-fi", "Lo-fi", "Lo-fi"),
    ("boom_bap", "Boom bap", "Boom bap", "Boom bap"),
    ("hip_hop", "Hip hop", "Hip hop", "Hip hop"),
    ("rnb", "R&B", "R&B", "R&B"),
    ("reggaeton", "Reggaeton", "Reggaeton", "Reggaetón"),
    ("afrobeats", "Afrobeats", "Afrobeats", "Afrobeats"),
    ("amapiano", "Amapiano", "Amapiano", "Amapiano"),
    ("jersey_club", "Jersey club", "Jersey club", "Jersey club"),
    ("garage", "Garage", "Garage", "Garage"),
    ("pop", "Pop", "Pop", "Pop"),
    ("edm", "EDM", "EDM", "EDM"),
    ("brega", "Brega e piseiro", "Brega", "Brega"),
    (
        "pagode",
        "Pagode e samba",
        "Pagode and samba",
        "Pagode y samba",
    ),
    ("sertanejo", "Sertanejo", "Sertanejo", "Sertanejo"),
    ("rock", "Rock", "Rock", "Rock"),
    ("jazz", "Jazz", "Jazz", "Jazz"),
    ("soul", "Soul", "Soul", "Soul"),
    ("ambient", "Ambiente", "Ambient", "Ambiente"),
];

/// The display name of an instrument or genre id.
pub fn label(lang: Lang, id: &str) -> String {
    match LABELS.iter().find(|l| l.0 == id) {
        Some((_, pt, en, es)) => match lang {
            Lang::Pt => pt,
            Lang::En => en,
            Lang::Es => es,
        }
        .to_string(),
        None => id.replace('_', " "),
    }
}

/// English phrases that describe each instrument, for when the library has no
/// named examples of it yet and the AI has to go by the description.
pub fn describe_instrument(id: &str) -> String {
    let what = match id {
        "808" => "808 bass",
        "kick" => "kick drum",
        "snare" => "snare drum",
        "hat" | "hat_closed" => "closed hi hat",
        "hat_open" => "open hi hat",
        "cymbal" => "crash cymbal",
        "rim" => "rimshot",
        "perc" => "percussion hit",
        "keys" => "piano",
        "fx" => "sound effect",
        "vocal" => "vocal",
        other => other,
    };
    format!("the sound of a {what}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_get_separators() {
        assert_eq!(num(Lang::Pt, 120500), "120.500");
        assert_eq!(num(Lang::En, 1234567), "1,234,567");
        assert_eq!(num(Lang::Es, 999), "999");
        assert_eq!(num(Lang::Pt, -1000), "-1.000");
    }

    #[test]
    fn every_string_has_three_languages() {
        for (key, pt, en, es) in STRINGS {
            assert!(!pt.is_empty() && !en.is_empty() && !es.is_empty(), "{key}");
        }
        assert_eq!(t(Lang::Pt, "favorites"), "Favoritos");
        assert_eq!(label(Lang::Pt, "snare"), "Caixa");
        assert_eq!(label(Lang::En, "unknown_thing"), "unknown thing");
        assert_eq!(Lang::from_code("pt_BR.UTF-8"), Some(Lang::Pt));
    }

    #[test]
    fn every_instrument_and_genre_has_a_name() {
        for (id, _) in soundcrate_core::tags::INSTRUMENTS
            .iter()
            .chain(soundcrate_core::tags::GENRES)
        {
            assert!(LABELS.iter().any(|l| l.0 == *id), "{id}");
        }
    }

    #[test]
    fn every_key_the_app_uses_exists() {
        // A missing key shows "…" on screen, so catch it here.
        for src in [include_str!("view.rs"), include_str!("main.rs")] {
            for marker in ["t(lang, \"", "t(self.lang, \"", "t(this.lang, \""] {
                for part in src.split(marker).skip(1) {
                    let key = part.split('"').next().unwrap();
                    assert!(STRINGS.iter().any(|s| s.0 == key), "missing string {key}");
                }
            }
        }
    }
}

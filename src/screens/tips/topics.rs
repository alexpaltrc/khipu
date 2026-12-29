/*
 * This file is part of Khipu.
 *
 * Copyright (C) 2026 Alex Palacios
 *
 * Khipu is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * Khipu is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with Khipu.  If not, see <https://www.gnu.org/licenses/>.
 */

//! What Consejos says: one topic to each thing somebody comes to do, the everyday ones first, and the
//! shortcuts at the end, as the reference they are.
//!
//! It is true of the screens as they are: the controls are called here by the very words that are on
//! them, and the keys are printed from the table (`crate::screens::keys`). A shortcut that Windows did
//! not give to Khipu is in no topic, because Ajustes has no box to change it in either.
//!
//! **Not here:** drawing any of it ([`super`]).

use gpui::{App, SharedString};
use khipu_kit::keys::{KeyNames, shortcuts};

use crate::app::AppState;
use crate::app::words::text;
use crate::hotkey;
use crate::i18n::fill;
use crate::screens::keys;

pub struct Topic {
    pub title: &'static str,
    pub parts: Vec<Part>,
}

pub enum Part {
    Text(String),
    /// Something with a name of its own, and what it is.
    About(&'static str, String),
    /// The picture of the taskbar.
    Tray,
    /// What to press, and what it does.
    Keys(Vec<(SharedString, &'static str)>),
}

/// What comes before the topics: what an expansion is, with one to look at.
pub struct Lead {
    pub title: &'static str,
    pub text: &'static str,
    pub trigger: String,
    pub result: &'static str,
    /// Over the trigger, and over what appears.
    pub heads: [&'static str; 2],
    pub note: String,
}

pub fn lead(model: &AppState) -> Lead {
    let t = model.t();
    let say = |es, en, fil, hi| text(model, es, en, fil, hi);
    // With their own prefix: it is what they would really type.
    let prefix = model.settings.prefix.trim();
    let note = say(
        "Lo que escribes es el activador, y lo que aparece en su lugar es el texto: juntos forman una expansión. El «{prefix}» del principio es el prefijo, y evita que una palabra corriente active una expansión. Se cambia en {settings}.",
        "What you type is the trigger, and what appears in its place is the text: together they make an expansion. The “{prefix}” at the start is the prefix, and it keeps an ordinary word from firing an expansion. You change it in {settings}.",
        "Ang tine-type mo ang trigger, at ang lumalabas kapalit nito ang teksto: magkasama silang bumubuo ng isang expansion. Ang “{prefix}” sa simula ang prefix, at pinipigilan nitong ma-trigger ng karaniwang salita ang isang expansion. Mababago ito sa {settings}.",
        "आप जो लिखते हैं वह ट्रिगर है, और उसकी जगह जो दिखता है वह टेक्स्ट: दोनों मिलकर एक विस्तार बनाते हैं। शुरुआत का “{prefix}” उपसर्ग है, जो किसी आम शब्द को विस्तार चलाने से रोकता है। इसे {settings} में बदला जाता है।",
    );
    Lead {
        title: say("Escribe menos, di lo mismo", "Type less, say the same", "Mas kaunting type, parehong sinasabi", "कम लिखें, वही कहें"),
        text: say(
            "Eliges un activador corto, escribes el texto una sola vez y, a partir de ahí, Khipu lo completa por ti en cualquier programa.",
            "You pick a short trigger, write the text once, and from then on Khipu completes it for you in any program.",
            "Pumili ka ng maikling trigger, isulat ang teksto nang minsanan, at mula noon ay kukumpletuhin ito ng Khipu para sa iyo sa kahit anong program.",
            "एक छोटा ट्रिगर चुनें, टेक्स्ट एक बार लिखें, और उसके बाद Khipu उसे किसी भी प्रोग्राम में आपके लिए पूरा कर देगा।",
        ),
        trigger: format!("{prefix}{}", say("hola", "hi", "kumusta", "namaste")),
        result: say("Hola, ¿en qué puedo ayudarte?", "Hi, how can I help you?", "Kumusta, paano kita matutulungan?", "नमस्ते, मैं आपकी कैसे मदद कर सकता हूँ?"),
        heads: [say("Activador", "Trigger", "Trigger", "ट्रिगर"), say("Aparece", "Appears", "Lalabas", "दिखता है")],
        note: fill(note, &[("prefix", prefix), ("settings", t.settings_title)]),
    }
}

pub fn topics(model: &AppState, cx: &App) -> Vec<Topic> {
    use Part::{About, Keys, Text, Tray};
    let t = model.t();
    let lang = model.settings.lang;
    let say = |es, en, fil, hi| text(model, es, en, fil, hi);
    let topic = |title, parts| Topic { title, parts };
    let to_search = model.search_shortcut.label(lang);
    let options = say("Opciones de carpeta", "Folder options", "Mga opsyon ng folder", "फ़ोल्डर विकल्प");

    let more = say("Más opciones", "More options", "Iba pang opsyon", "और विकल्प");

    let mut search = fill(t.tip_search_body, &[("keys", &to_search)]);
    if model.hotkey.is_some() {
        let change = say(
            "La combinación se cambia en {settings}.",
            "You change the combination in {settings}.",
            "Napapalitan ang kombinasyon sa {settings}.",
            "संयोजन {settings} में बदला जाता है।",
        );
        search = format!("{search} {}", fill(change, &[("settings", t.settings_title)]));
    }

    let folders = say(
        "Haz clic en el buscador de la lista y debajo salen tus carpetas: elige una, o {none}, y la lista muestra solo lo que hay ahí. También la encuentras escribiendo su nombre, y con la × vuelves a verlo todo. Para mover varias expansiones de una vez, elige {select} en el menú «…»; para mover una sola, arrástrala: abajo aparecen tus carpetas para soltarla en una, y también está Mover en su clic derecho. Debajo del buscador están además {new} y, con una carpeta elegida, {options}, donde puedes cambiarle el nombre o el prefijo, apagarla, exportarla o eliminarla.",
        "Click the list's search box and your folders come out under it: choose one, or {none}, and the list shows only what is in there. Typing its name finds it too, and the × brings everything back. To move several expansions at once, choose {select} in the “…” menu; to move one, drag it: your folders appear at the bottom to drop it on, and Move is also on its right-click menu. Under the search box there is also {new} and, with a folder chosen, {options}, where you can rename a folder, change its prefix, turn it off, export it or delete it.",
        "I-click ang search box ng listahan at lalabas sa ilalim nito ang mga folder mo: pumili ng isa, o ng {none}, at ang laman lang nito ang ipapakita ng listahan. Mahahanap din ito kapag tinype ang pangalan nito, at ibinabalik ng × ang lahat. Para maglipat ng ilang expansion nang sabay, piliin ang {select} sa menu na “…”; para sa isa, i-drag ito: lilitaw ang mga folder mo sa ibaba para doon ito bitawan, at nasa right-click menu rin nito ang Ilipat. Nasa ilalim din ng search box ang {new} at, kapag may napiling folder, ang {options}, kung saan mapapalitan ang pangalan o prefix, mapapatay, mai-e-export o matatanggal ang folder.",
        "सूची के खोज बॉक्स पर क्लिक करें और उसके नीचे आपके फ़ोल्डर दिखेंगे: एक चुनें, या {none}, और सूची केवल उसी की चीज़ें दिखाएगी। उसका नाम लिखने से भी वह मिल जाता है, और × से सब कुछ फिर दिखता है। एक साथ कई विस्तार ले जाने के लिए “…” मेनू में {select} चुनें; एक को ले जाने के लिए उसे खींचें: नीचे आपके फ़ोल्डर दिखते हैं, किसी एक पर छोड़ दें; उसके दायाँ-क्लिक मेनू में “ले जाएँ” भी है। खोज बॉक्स के नीचे {new} भी है और फ़ोल्डर चुनने पर {options}, जहाँ फ़ोल्डर का नाम या उपसर्ग बदल सकते हैं, उसे बंद, निर्यात या हटा सकते हैं।",
    );
    let folders = fill(
        folders,
        &[

            ("none", t.no_folder),
            ("select", say("Seleccionar varias", "Select several", "Pumili ng ilan", "कई चुनें")),
            ("new", t.new_folder),
            ("options", options),
        ],
    );

    // Letters and not a prefix, which can only be signs: what is searched for is what a word starts with.
    let list = say(
        "Para lo que consultas a menudo —medicamentos, clientes, direcciones—, empieza todos sus activadores con las mismas letras: ddd y el nombre, como en {example}. Escribe ddd en el buscador de la lista o en el de {keys} y aparecen todos; sigue con las primeras letras del nombre y queda solo el que buscas.",
        "For things you look up often — medicines, clients, addresses — start all their triggers with the same letters: ddd and the name, as in {example}. Type ddd in the list's search box or in the {keys} one and they all appear; go on with the first letters of the name and only the one you want is left.",
        "Para sa mga madalas mong hanapin — gamot, kliyente, address — simulan ang lahat ng trigger nila sa parehong mga letra: ddd at ang pangalan, gaya ng {example}. I-type ang ddd sa paghahanap ng listahan o sa {keys} at lalabas silang lahat; ituloy ang unang mga letra ng pangalan at matitira na lang ang hinahanap mo.",
        "जो चीज़ें आप अक्सर देखते हैं — दवाइयाँ, ग्राहक, पते — उनके सभी ट्रिगर एक जैसे अक्षरों से शुरू करें: ddd और फिर नाम, जैसे {example}। सूची की खोज में या {keys} वाली खोज में ddd लिखें और सभी दिख जाएँगे; नाम के शुरुआती अक्षर लिखते जाएँ और केवल वही बचेगा जो आप चाहते हैं।",
    );
    let list = fill(list, &[("example", &format!("{}dddparacetamol", model.settings.prefix)), ("keys", &to_search)]);

    let pause = say(
        "{pause}, en {more}, detiene las expansiones sin cerrar nada; {resume}, en el mismo sitio, las pone otra vez en marcha.",
        "{pause}, in {more}, stops expansions without closing anything; {resume}, in the same place, gets them going again.",
        "Pinapatigil ng {pause}, sa {more}, ang mga expansion nang walang isinasara; {resume}, sa parehong lugar, para gumana ulit ang mga ito.",
        "{more} में {pause} बिना कुछ बंद किए विस्तार रोक देता है; उसी जगह {resume} उन्हें फिर चालू कर देता है।",
    );
    let share = say(
        "En {settings} › {transfer} eliges qué carpetas exportar a un archivo; también puedes exportar una sola desde {options}. Quien lo reciba lo importa desde {settings}: se conservan las carpetas y los activadores que ya tenga se omiten, nunca se reemplazan.",
        "In {settings} › {transfer} you choose which folders to export to a file; you can also export just one from {options}. Whoever receives it imports it from {settings}: folders are kept, and triggers they already have are skipped, never replaced.",
        "Sa {settings} › {transfer}, pipiliin mo kung aling mga folder ang ie-export sa isang file; puwede ring isa lang mula sa {options}. Ini-import ito ng tatanggap mula sa {settings}: mananatili ang mga folder, at lalaktawan ang mga trigger na mayroon na siya — hindi pinapalitan.",
        "{settings} › {transfer} में आप चुनते हैं कि कौन-से फ़ोल्डर फ़ाइल में निर्यात करने हैं; {options} से केवल एक भी निर्यात कर सकते हैं। पाने वाला उसे {settings} से आयात करता है: फ़ोल्डर बने रहते हैं, और जो ट्रिगर उसके पास पहले से हैं वे छोड़ दिए जाते हैं, बदले नहीं जाते।",
    );
    let share = fill(share, &[("settings", t.settings_title), ("transfer", t.transfer_section), ("options", options)]);

    // By the names they have there, and in the same order.
    let mut settings = vec![
        About(t.appearance_section, t.theme_hint.into()),
        About(t.language_section, t.language_hint.into()),
        About(t.prefix_section, t.prefix_hint.into()),
        About(
            say("No expandir en", "Don't expand in", "Huwag mag-expand sa", "इनमें विस्तार न करें"),
            say(
                "Programas donde tus expansiones no se activan, como un juego o un gestor de contraseñas. Haz clic en Añadir y elige entre los que tienes abiertos; la × lo quita de la lista. Un navegador cuenta entero, con todas sus páginas.",
                "Programs where your expansions don't work, such as a game or a password manager. Press Add and choose from the ones you have open; the × takes one back off. A browser counts whole, every page in it.",
                "Mga program kung saan hindi gagana ang mga expansion mo, gaya ng laro o password manager. Pindutin ang Magdagdag at pumili sa mga bukas mo ngayon; inaalis ito ng ×. Buo ang browser, kasama ang lahat ng page nito.",
                "वे प्रोग्राम जिनमें आपके विस्तार काम नहीं करते, जैसे कोई गेम या पासवर्ड मैनेजर। “जोड़ें” दबाएँ और अभी खुले प्रोग्रामों में से चुनें; × उसे सूची से हटा देता है। ब्राउज़र पूरा गिना जाता है, उसके सभी पेज समेत।",
            ).into(),
        ),
    ];
    if model.hotkey.is_some() {
        let how = say(
            "Abre el buscador desde cualquier programa. Haz clic en el recuadro y presiona la combinación nueva; el botón de al lado vuelve a {keys}.",
            "Opens the search box from any program. Click the box and press the new combination; the button beside it goes back to {keys}.",
            "Binubuksan nito ang search box mula sa kahit anong program. I-click ang kahon at pindutin ang bagong kombinasyon; ibinabalik ng button sa tabi nito sa {keys}.",
            "किसी भी प्रोग्राम से खोज बॉक्स खोलता है। बॉक्स पर क्लिक करें और नया संयोजन दबाएँ; बगल वाला बटन {keys} पर वापस ले जाता है।",
        );
        settings.push(About(t.launcher_shortcut_section, fill(how, &[("keys", &hotkey::DEFAULT.label(lang))])));
    }

    vec![
        topic(
            say("Iniciar con Windows", "Start with Windows", "Magsimula kasama ng Windows", "Windows के साथ शुरू करें"),
            vec![
                Text(say(
                    "Khipu se abre solo al iniciar sesión, junto al reloj y sin ventana, para que tus expansiones funcionen desde el primer momento sin que tengas que acordarte de abrirlo.",
                    "Khipu opens by itself when you sign in, beside the clock and without a window, so your expansions work from the first moment without you having to remember to open it.",
                    "Kusang bumubukas ang Khipu pag-sign in mo, sa tabi ng orasan at walang window, para gumana ang mga expansion mo mula sa unang sandali nang hindi mo kailangang tandaang buksan ito.",
                    "साइन इन करते ही Khipu अपने आप घड़ी के पास, बिना विंडो के खुल जाता है, ताकि आपके विस्तार पहले पल से काम करें और आपको इसे खोलना याद न रखना पड़े।",
                ).into()),
                // Ajustes has no switch for it: Windows has the one that counts.
                Text(say(
                    "Para que no se abra solo, ve a Configuración de Windows › Aplicaciones › Inicio y apaga Khipu; también está en el Administrador de tareas, en Aplicaciones de inicio.",
                    "To keep it from opening by itself, go to Windows Settings › Apps › Startup and turn Khipu off; it is also in Task Manager, under Startup apps.",
                    "Para hindi ito kusang bumukas, pumunta sa Windows Settings › Apps › Startup at i-off ang Khipu; nasa Task Manager din ito, sa Startup apps.",
                    "इसे अपने आप खुलने से रोकने के लिए Windows सेटिंग्स › ऐप्स › स्टार्टअप में जाकर Khipu बंद करें; यह टास्क मैनेजर में स्टार्टअप ऐप्स के अंदर भी है।",
                ).into()),
            ],
        ),
        topic(
            say("Encontrar y editar", "Find and edit", "Hanapin at i-edit", "खोजें और संपादित करें"),
            vec![Text(say(
                "Busca por el activador, por su nombre o por el texto que inserta; Ctrl+F lleva el cursor al buscador. Haz clic en una fila para editarla; al volver, la lista sigue donde estaba. Con clic derecho la marcas como favorita, la mueves a otra carpeta, le cambias el activador, la apagas o la eliminas. Al hacer clic en el buscador puedes pedir solo tus favoritas, o solo las que tienen fecha u hora, preguntas o nada más que texto.",
                "Search by the trigger, by its name or by the text it inserts; Ctrl+F puts the cursor in the search box. Click a row to edit it; when you come back, the list is where you left it. Right-click it to make it a favorite, move it to another folder, change its trigger, turn it off or delete it. Click the search box to ask for only your favorites, or only those with a date or time, with questions or with nothing but text.",
                "Maghanap gamit ang trigger, ang pangalan nito o ang tekstong ipinapasok nito; dinadala ng Ctrl+F ang cursor sa paghahanap. I-click ang isang row para i-edit ito; pagbalik mo, nasa dati pa rin ang listahan. I-right-click ito para gawing paborito, ilipat sa ibang folder, palitan ang trigger, patayin o tanggalin. I-click ang search box para ipakita lang ang mga paborito mo, o ang mga may petsa o oras, may mga tanong o text lang.",
                "ट्रिगर से, उसके नाम से या उसके डाले जाने वाले टेक्स्ट से खोजें; Ctrl+F कर्सर को खोज बॉक्स में ले जाता है। किसी पंक्ति को संपादित करने के लिए उस पर क्लिक करें; लौटने पर सूची वहीं रहती है जहाँ आपने छोड़ी थी। दायाँ क्लिक करके उसे पसंदीदा बनाएँ, दूसरे फ़ोल्डर में ले जाएँ, ट्रिगर बदलें, बंद करें या हटाएँ। खोज बॉक्स पर क्लिक करके केवल अपने पसंदीदा देखें, या केवल वे जिनमें तारीख या समय, सवाल या सिर्फ़ टेक्स्ट है।",
            ).into())],
        ),
        topic(
            say("Buscar desde cualquier programa", "Search from any program", "Maghanap mula sa kahit anong program", "किसी भी प्रोग्राम से खोजें"),
            vec![Text(search)],
        ),
        topic(
            say("Organizar en carpetas", "Organize into folders", "Ayusin sa mga folder", "फ़ोल्डर में व्यवस्थित करें"),
            vec![
                Text(folders),
                Text(say(
                    "Eliminar una carpeta elimina también las expansiones que contiene. Si te arrepientes, usa Deshacer.",
                    "Deleting a folder also deletes the expansions inside it. If you change your mind, use Undo.",
                    "Ang pagtanggal ng folder ay tinatanggal din ang mga expansion sa loob nito. Kung magbago ang isip mo, gamitin ang I-undo.",
                    "फ़ोल्डर हटाने पर उसके अंदर के विस्तार भी हट जाते हैं। मन बदल जाए तो “पूर्ववत करें” चुनें।",
                ).into()),
            ],
        ),
        topic(
            say("Armar una lista de consulta", "Build a lookup list", "Gumawa ng listahang madaling hanapin", "खोजने लायक सूची बनाएँ"),
            vec![
                Text(list),
                Text(say(
                    "Si además los guardas en una carpeta propia, elígela en el buscador y los ves todos juntos.",
                    "If you also keep them in a folder of their own, choose it in the search box and you see them all together.",
                    "Kung ilalagay mo rin sila sa sarili nilang folder, piliin ito sa kahon ng paghahanap at makikita mo silang lahat nang magkakasama.",
                    "अगर आप उन्हें अपने अलग फ़ोल्डर में भी रखें, तो खोज बॉक्स में उसे चुनें और सभी एक साथ दिखेंगे।",
                ).into()),
            ],
        ),
        topic(
            say("Usar fechas", "Use dates", "Gumamit ng petsa", "तारीख़ का उपयोग"),
            vec![Text(say(
                "En el editor, haz clic en Fecha debajo del texto, y la fecha entra donde está el cursor. En su burbuja eliges cómo se escribe: hay cuatro formatos listos y uno que armas por bloques, con el idioma de los meses. En la lista ves la de hoy, y al usar la expansión se escribe la de ese momento.",
                "In the editor, press Date under the text, and the date goes in where the cursor is. In its bubble you choose how it is written: there are four ready-made formats and one you build from blocks, with the language of the months. The list shows today's, and using the expansion writes the one of that moment.",
                "Sa editor, pindutin ang Petsa sa ilalim ng teksto, at papasok ang petsa kung nasaan ang cursor. Sa bubble nito pipiliin mo kung paano ito isusulat: may apat na handang format at isa na binubuo mo sa mga block, kasama ang wika ng mga buwan. Ang ngayon ang makikita sa listahan, at ang sa sandaling iyon ang isusulat kapag ginamit mo ang expansion.",
                "संपादक में, टेक्स्ट के नीचे तारीख़ दबाएँ, और तारीख़ वहीं आ जाती है जहाँ कर्सर है। उसके बबल में आप चुनते हैं कि वह कैसे लिखी जाए: चार तैयार प्रारूप हैं और एक जिसे आप ब्लॉक से बनाते हैं, महीनों की भाषा के साथ। सूची में आज की तारीख़ दिखती है, और विस्तार उपयोग करने पर उसी पल की लिखी जाती है।",
            ).into())],
        ),
        topic(
            say("Preguntar al usarla", "Ask when it is used", "Magtanong habang ginagamit", "उपयोग करते समय पूछें"),
            vec![Text(say(
                "En el editor, haz clic en Pregunta debajo del texto para dejar un hueco que llenas cada vez: al usar la expansión, Khipu te hace la pregunta en una ventana pequeña y tu respuesta se escribe ahí. Si seleccionas una palabra antes, esa palabra se vuelve la pregunta. En su burbuja eliges si se contesta escribiendo o eligiendo entre opciones.",
                "In the editor, press Question under the text to leave a gap you fill each time: when you use the expansion, Khipu asks you in a small window and your answer is written there. Select a word before pressing it and that word becomes the question. In its bubble you choose whether it is answered by typing or by picking from options.",
                "Sa editor, pindutin ang Tanong sa ilalim ng teksto para mag-iwan ng puwang na pinupunan mo bawat beses: kapag ginamit mo ang expansion, itatanong ito ng Khipu sa isang maliit na window at doon isusulat ang sagot mo. Kung pipili ka ng salita bago ito pindutin, ang salitang iyon ang magiging tanong. Sa bubble nito pipiliin mo kung isusulat ang sagot o pipiliin mula sa mga pagpipilian.",
                "संपादक में, टेक्स्ट के नीचे सवाल दबाएँ ताकि एक खाली जगह बने जिसे आप हर बार भरें: विस्तार उपयोग करने पर Khipu एक छोटी विंडो में आपसे पूछता है और आपका जवाब वहीं लिखा जाता है। दबाने से पहले कोई शब्द चुनें तो वही शब्द सवाल बन जाता है। उसके बबल में आप चुनते हैं कि जवाब लिखकर दिया जाए या विकल्पों में से चुनकर।",
            ).into())],
        ),
        topic(
            say("Apagar expansiones", "Turn expansions off", "Patayin ang mga expansion", "विस्तार बंद करना"),
            vec![Text(say(
                "Para dejar de usar una expansión sin perderla, haz clic derecho en ella y elige Apagar. Apagada no se expande ni aparece en el buscador, pero sigue en la lista, más tenue y al final de su carpeta, lista para encenderla igual. Desde las opciones de una carpeta se apaga la carpeta entera, y con Seleccionar varias, muchas a la vez.",
                "To stop using an expansion without losing it, right-click it and choose Turn off. Off, it neither expands nor shows in search, but it stays in the list, dimmer and at the end of its folder, ready to turn back on the same way. A folder's options turn off the whole folder, and Select several turns off many at once.",
                "Para itigil ang paggamit ng isang expansion nang hindi ito nawawala, i-right-click ito at piliin ang Patayin. Kapag nakapatay, hindi ito nag-e-expand at hindi lumalabas sa paghahanap, pero nananatili ito sa listahan, mas malabo at nasa dulo ng folder nito, handang buksang muli sa parehong paraan. Sa mga opsyon ng isang folder, mapapatay ang buong folder, at sa Pumili ng ilan, marami nang sabay.",
                "किसी विस्तार को खोए बिना उसका उपयोग रोकने के लिए उस पर दायाँ क्लिक करें और “बंद करें” चुनें। बंद होने पर वह न विस्तार करता है, न खोज में दिखता है, पर सूची में रहता है, हल्का और अपने फ़ोल्डर के अंत में, उसी तरह फिर चालू करने के लिए तैयार। फ़ोल्डर के विकल्पों से पूरा फ़ोल्डर बंद होता है, और “कई चुनें” से कई एक साथ।",
            ).into())],
        ),
        topic(t.tip_undo_title, vec![Text(t.tip_undo_body.into())]),
        topic(
            say("Pausar y usar la bandeja", "Pause and use the tray", "Mag-pause at gamitin ang tray", "रोकें और ट्रे का उपयोग"),
            vec![
                Text(fill(pause, &[("pause", t.tray_pause), ("resume", t.tray_resume), ("more", more)])),
                About(t.tip_pause_title, t.tip_pause_body.into()),
                About(t.tip_where_title, t.tip_where_body.into()),
                About(t.tip_pin_title, t.tip_pin_body.into()),
                Tray,
            ],
        ),
        topic(say("Importar y exportar", "Import and export", "Mag-import at mag-export", "आयात और निर्यात"), vec![Text(share)]),
        topic(t.settings_title, settings),
        topic(say("Atajos de teclado", "Keyboard shortcuts", "Mga keyboard shortcut", "कीबोर्ड शॉर्टकट"), vec![Keys(table(model, cx))]),
    ]
}

fn table(model: &AppState, cx: &App) -> Vec<(SharedString, &'static str)> {
    let say = |es, en, fil, hi| text(model, es, en, fil, hi);
    let of = |action: &dyn gpui::Action| shortcuts(action, cx).join(&format!(" {} ", say("o", "or", "o", "या")));
    let one = |action: &dyn gpui::Action| shortcuts(action, cx).into_iter().next().unwrap_or_default();
    let two = |a: &dyn gpui::Action, b: &dyn gpui::Action| format!("{} {}", one(a), one(b));
    let click = |held: &str| format!("{held}+{}", say("clic", "click", "click", "click"));
    let shift = cx.try_global::<KeyNames>().cloned().unwrap_or_default().shift;
    vec![
        (one(&keys::New), say("Nueva expansión", "New expansion", "Bagong expansion", "नया विस्तार")),
        (of(&keys::Find).into(), say("Ir al buscador", "Go to the search box", "Pumunta sa paghahanap", "खोज बॉक्स पर जाएँ")),
        (two(&keys::Up, &keys::Down).into(), say("Moverse por la lista", "Move through the list", "Gumalaw sa listahan", "सूची में चलें")),
        (one(&keys::Open), say("Editar la expansión marcada", "Edit the marked expansion", "I-edit ang naka-markang expansion", "चिह्नित विस्तार संपादित करें")),
        (one(&keys::Delete), say("Eliminar la expansión marcada", "Delete the marked expansion", "Tanggalin ang naka-markang expansion", "चिह्नित विस्तार हटाएँ")),
        (one(&keys::Rename), say(
            "Opciones de la carpeta que estás viendo",
            "Options for the folder you are viewing",
            "Mga opsyon ng folder na tinitingnan mo",
            "जो फ़ोल्डर देख रहे हैं उसके विकल्प",
        )),
        (two(&keys::Undo, &keys::Redo).into(), say(
            "Deshacer y rehacer el último cambio",
            "Undo and redo the last change",
            "I-undo at i-redo ang huling pagbabago",
            "पिछला बदलाव पूर्ववत करें और फिर से करें",
        )),
        (one(&keys::Save), say("Guardar en el editor", "Save in the editor", "I-save sa editor", "संपादक में सहेजें")),
        (
            one(&keys::Back),
            say(
                "Cerrar el menú o el diálogo; vaciar la búsqueda; salir del editor",
                "Close the menu or the dialog; clear the search; leave the editor",
                "Isara ang menu o dialog; burahin ang hinahanap; umalis sa editor",
                "मेनू या संवाद बंद करें; खोज खाली करें; संपादक से निकलें",
            ),
        ),
        (click("Ctrl").into(), say(
            "Añadir una expansión a la selección",
            "Add one expansion to the selection",
            "Magdagdag ng isang expansion sa pinili",
            "चयन में एक विस्तार जोड़ें",
        )),
        (click(&shift).into(), say("Seleccionar todo el intervalo", "Select the whole range", "Piliin ang buong hanay", "पूरी श्रेणी चुनें")),
    ]
}

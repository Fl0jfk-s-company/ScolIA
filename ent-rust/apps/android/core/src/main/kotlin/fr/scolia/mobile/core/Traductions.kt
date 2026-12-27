package fr.scolia.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

// Traduction des messages aux familles (I-015). Aide à la lecture : l'original fait foi et reste visible (« voir
// l'original »). Le serveur décide seul de ce qui est traduit ; l'appli affiche. Phrases écrites d'avance, les mêmes que
// sur le web (`ent-types/src/traduction.rs`).

@Serializable
data class Traduction(
    val langue: String,
    /** `a_faire`, `en_cours`, `traduite`, `refusee`, `echec`, ou `inutile` en réponse à une demande. */
    val etat: String,
    val texte: String? = null,
    val motif: String? = null,
    val automatique: Boolean = false,
)

data class LibellesTraduction(
    val voirOriginal: String,
    val voirTraduction: String,
    val traduire: String,
    val enCours: String,
    val signaler: String,
)

object Traductions {
    const val AUTOMATIQUES = 5

    /** Noms écrits dans leur langue. */
    val LANGUES = listOf(
        "fr" to "Français",
        "en" to "English",
        "ar" to "العربية",
        "es" to "Español",
        "pt" to "Português",
        "tr" to "Türkçe",
        "ro" to "Română",
        "uk" to "Українська",
        "ru" to "Русский",
        "zh" to "中文",
    )

    private val MENTIONS = mapOf(
        "fr" to "Traduction automatique. Seul le message d'origine fait foi.",
        "en" to "Automatic translation. Only the original message is authoritative.",
        "ar" to "ترجمة آلية. النص الأصلي وحده هو المعتمد.",
        "es" to "Traducción automática. Solo el mensaje original es válido.",
        "pt" to "Tradução automática. Só a mensagem original faz fé.",
        "tr" to "Otomatik çeviri. Yalnızca asıl mesaj geçerlidir.",
        "ro" to "Traducere automată. Doar mesajul original este valabil.",
        "uk" to "Автоматичний переклад. Чинним є лише оригінал повідомлення.",
        "ru" to "Автоматический перевод. Юридическую силу имеет только оригинал сообщения.",
        "zh" to "机器翻译。仅原文有效。",
    )
    private val REFUS = mapOf(
        "fr" to "Ce message n'est pas traduit automatiquement. Contactez l'établissement.",
        "en" to "This message is not translated automatically. Please contact the school.",
        "ar" to "لا تتم ترجمة هذه الرسالة آليا. يرجى الاتصال بالمؤسسة.",
        "es" to "Este mensaje no se traduce automáticamente. Póngase en contacto con el centro.",
        "pt" to "Esta mensagem não é traduzida automaticamente. Contacte a escola.",
        "tr" to "Bu mesaj otomatik olarak çevrilmiyor. Lütfen okulla iletişime geçin.",
        "ro" to "Acest mesaj nu este tradus automat. Contactați școala.",
        "uk" to "Це повідомлення не перекладається автоматично. Зверніться до навчального закладу.",
        "ru" to "Это сообщение не переводится автоматически. Свяжитесь с учебным заведением.",
        "zh" to "此消息不进行自动翻译。请联系学校。",
    )
    private val DOCUMENTS = mapOf(
        "fr" to "Document à lire en français ; demandez de l'aide à l'établissement.",
        "en" to "Document to be read in French. Ask the school for help.",
        "ar" to "وثيقة تقرأ بالفرنسية. اطلب المساعدة من المؤسسة.",
        "es" to "Documento para leer en francés. Pida ayuda al centro.",
        "pt" to "Documento para ler em francês. Peça ajuda à escola.",
        "tr" to "Belge Fransızca okunmalıdır. Okuldan yardım isteyin.",
        "ro" to "Document de citit în franceză. Cereți ajutor școlii.",
        "uk" to "Документ потрібно читати французькою. Зверніться по допомогу до закладу.",
        "ru" to "Документ нужно читать по-французски. Обратитесь за помощью в учебное заведение.",
        "zh" to "文件须以法语阅读。请向学校寻求帮助。",
    )
    private val LIBELLES = mapOf(
        "fr" to LibellesTraduction("Voir l'original", "Voir la traduction", "Traduire", "Traduction en cours…", "Cette traduction est fausse"),
        "en" to LibellesTraduction("See the original", "See the translation", "Translate", "Translating…", "This translation is wrong"),
        "ar" to LibellesTraduction("عرض النص الأصلي", "عرض الترجمة", "ترجمة", "الترجمة جارية…", "هذه الترجمة خاطئة"),
        "es" to LibellesTraduction("Ver el original", "Ver la traducción", "Traducir", "Traduciendo…", "Esta traducción es errónea"),
        "pt" to LibellesTraduction("Ver o original", "Ver a tradução", "Traduzir", "A traduzir…", "Esta tradução está errada"),
        "tr" to LibellesTraduction("Aslını gör", "Çeviriyi gör", "Çevir", "Çevriliyor…", "Bu çeviri yanlış"),
        "ro" to LibellesTraduction("Vezi originalul", "Vezi traducerea", "Tradu", "Se traduce…", "Traducerea este greșită"),
        "uk" to LibellesTraduction("Показати оригінал", "Показати переклад", "Перекласти", "Перекладаємо…", "Переклад неправильний"),
        "ru" to LibellesTraduction("Показать оригинал", "Показать перевод", "Перевести", "Переводим…", "Перевод неверен"),
        "zh" to LibellesTraduction("查看原文", "查看译文", "翻译", "翻译中…", "译文有误"),
    )

    fun mention(langue: String): String = MENTIONS[langue] ?: MENTIONS.getValue("fr")

    fun libelles(langue: String): LibellesTraduction = LIBELLES[langue] ?: LIBELLES.getValue("fr")

    fun nom(langue: String): String = LANGUES.firstOrNull { it.first == langue }?.second ?: langue

    /** Message non traduit, dans la langue du lecteur : le motif santé n'est jamais dit. */
    fun phraseNonTraduit(t: Traduction): String = when {
        t.motif == "document" -> DOCUMENTS[t.langue] ?: DOCUMENTS.getValue("fr")
        t.langue == "fr" -> "Message non traduit automatiquement : à lire tel quel."
        else -> REFUS[t.langue] ?: REFUS.getValue("fr")
    }

    fun droiteAGauche(langue: String): Boolean = langue in setOf("ar", "fa", "he", "ur")

    /** À traduire d'office : les derniers qui attendent encore ([messages] du plus ancien au plus récent). */
    fun aDemander(messages: List<Message>, deja: Set<String>): List<String> =
        messages.asReversed()
            .filter { it.traduction?.let { t -> t.etat == "a_faire" && t.automatique } == true }
            .take(AUTOMATIQUES)
            .map { it.id }
            .filterNot { it in deja }

    fun langueDe(preferences: JsonObject): String =
        (preferences["langue"] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() } ?: "fr"

    /** Change la langue sans toucher au reste : `PUT` remplace toutes les préférences. */
    fun avecLangue(preferences: JsonObject, langue: String): JsonObject =
        JsonObject(preferences + ("langue" to JsonPrimitive(langue)))
}

suspend fun ApiClient.traduireMessage(filId: String, messageId: String): Traduction =
    postSansCorps("/messages/fils/${ApiClient.seg(filId)}/messages/${ApiClient.seg(messageId)}/traduction", Traduction.serializer())

suspend fun ApiClient.signalerTraduction(filId: String, messageId: String) =
    postSansReponse("/messages/fils/${ApiClient.seg(filId)}/messages/${ApiClient.seg(messageId)}/traduction/signaler")

suspend fun ApiClient.mesPreferencesContact(): JsonObject = get("/dossier/moi/preferences", JsonObject.serializer())

suspend fun ApiClient.definirMesPreferencesContact(p: JsonObject): JsonObject =
    put("/dossier/moi/preferences", p.toString(), JsonObject.serializer())

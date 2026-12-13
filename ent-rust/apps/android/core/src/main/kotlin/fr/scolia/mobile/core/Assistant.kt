package fr.scolia.mobile.core

import kotlinx.serialization.Serializable

// ---------- Assistant, documents de l'établissement (socle 30, lot CH7b côté serveur, CH9 côté appli) ----------
// Sources : `ent-api/src/ia.rs` (`POST /ia/documents/question`, `POST /ia/documents/rechercher`), `ent-types/src/ia.rs`
// (`QuestionDocumentIaBody`, `ReponseDocumentIaDto`, `SourceDocumentIaDto`). Personnel seulement (droit `ia.utiliser` à la portée de
// l'établissement) tant que l'AIPD n'ouvre pas les familles et les élèves ; **le serveur juge** (profil, tâche ouverte, quota).
// L'assistant ne répond qu'à partir des documents publiés pour la personne : les **sources sont toujours montrées** et, sans source,
// aucune réponse n'est inventée. Rien n'est gardé : ni cache hors ligne, ni historique ; la mention « assistant automatique »
// est toujours visible (art. 50 du règlement européen sur l'IA).

@Serializable
data class QuestionDocumentBody(val question: String)

@Serializable
data class SourceDocument(val id: String, val titre: String, val extrait: String = "")

/** `reponse` est absente quand le modèle n'a pas été appelé (recherche seule, rien trouvé, modèle coupé). */
@Serializable
data class ReponseDocument(
    val reponse: String? = null,
    val sources: List<SourceDocument> = emptyList(),
    val mention: String = Assistant.MENTION,
)

object Assistant {
    /** Aucune lecture ni écriture ne passe par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/ia/"

    const val MAX_QUESTION = 500

    const val MENTION = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."
    const val AUCUNE_SOURCE = "Aucun document publié pour vous ne répond à cette question. L'assistant n'invente pas de réponse : adressez-vous à l'établissement."
    const val SOURCES_SEULES = "Voici les documents qui correspondent à votre recherche."

    fun net(s: String): String = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    fun erreur(question: String): String? {
        val q = net(question)
        if (q.isEmpty()) return "Posez votre question en quelques mots."
        if (longueur(q) > MAX_QUESTION) return "Question de $MAX_QUESTION caractères au plus."
        return null
    }

    fun corps(question: String) = QuestionDocumentBody(net(question))

    /** Ce que l'écran affiche d'abord : la réponse de l'assistant, sinon l'explication (rien trouvé ou sources seules). */
    fun texteReponse(r: ReponseDocument): String =
        r.reponse?.trim()?.takeIf { it.isNotEmpty() } ?: if (r.sources.isEmpty()) AUCUNE_SOURCE else SOURCES_SEULES

    fun mention(r: ReponseDocument): String = r.mention.ifBlank { MENTION }

    /** Titre et court extrait de chaque source, en texte. */
    fun lignesSource(s: SourceDocument): Pair<String, String> = s.titre.trim() to s.extrait.trim()

    fun resume(r: ReponseDocument): String = when (r.sources.size) {
        0 -> "Aucun document ne correspond."
        1 -> "1 document trouvé."
        else -> "${r.sources.size} documents trouvés."
    }
}

/** `POST /ia/documents/question` : l'assistant répond à partir des seuls documents publiés pour la personne. */
suspend fun ApiClient.questionDocuments(corps: QuestionDocumentBody): ReponseDocument =
    post("/ia/documents/question", json.encodeToString(QuestionDocumentBody.serializer(), corps), ReponseDocument.serializer())

/** `POST /ia/documents/rechercher` : recherche seule, sans modèle (servie même modèle coupé). */
suspend fun ApiClient.rechercherDocuments(corps: QuestionDocumentBody): ReponseDocument =
    post("/ia/documents/rechercher", json.encodeToString(QuestionDocumentBody.serializer(), corps), ReponseDocument.serializer())

// ---------- Module (registre) ----------

/** Assistant (socle 30) : questions sur les documents de l'établissement. Personnel autorisé à utiliser l'assistant. */
val MODULE_ASSISTANT = Module("ASSISTANT", "Assistant", 230, "message")

val DECLARATION_ASSISTANT = declarer(MODULE_ASSISTANT) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("ia.utiliser") }

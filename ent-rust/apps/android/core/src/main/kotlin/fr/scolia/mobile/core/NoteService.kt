package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Note de service aux personnels (lot AN10) : brouillon, aperçu, publication confirmée ----------
// Source : `ent-api/src/publications_an1a.rs`, `ent-types/src/publications.rs`. Le serveur juge le droit `annonces.publier`,
// calcule les destinataires et refuse une publication dont l'aperçu n'est plus à jour.

@Serializable
data class CritereAudience(val sens: String = "inclure", val type: String)

@Serializable
data class NouvelleNote(
    val titre: String,
    val corps: String,
    val criteres: List<CritereAudience>,
    val nature: String = "note_service",
    @SerialName("public_vise") val publicVise: String = "personnels",
    val importance: String = "normale",
)

@Serializable
data class ModificationNote(val titre: String, val corps: String, val criteres: List<CritereAudience>)

/** Ce que l'appli lit d'une publication ; le reste est ignoré. */
@Serializable
data class BrouillonNote(val id: String, val statut: String = "brouillon")

@Serializable
data class ApercuNote(
    @SerialName("nb_destinataires") val nbDestinataires: Int,
    val empreinte: String,
)

@Serializable
data class ConfirmationNote(val empreinte: String, @SerialName("nb_destinataires") val nbDestinataires: Int)

object NoteService {
    const val TITRE_MAX = 120
    const val CORPS_MAX = 8000
    const val CHEMIN = "/publications"
    const val TOUS = "etablissement"

    val MODULE = Module("NOTE_SERVICE", "Note de service", 113, "message")

    /** Viser des personnels demande le droit à la portée de l'établissement. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && c.aEtablissement("annonces.publier")
    }

    val PUBLICS = listOf(
        TOUS to "Tous les personnels",
        "enseignants" to "Enseignants",
        "vie_scolaire" to "Vie scolaire",
        "administratifs" to "Administratifs",
        "direction" to "Direction",
        "sante" to "Santé",
        "autres_personnels" to "Autres personnels",
    )

    /** « Tous les personnels » remplace les autres choix. */
    fun basculer(choix: Set<String>, type: String): Set<String> = when {
        type in choix -> choix - type
        type == TOUS -> setOf(TOUS)
        else -> choix - TOUS + type
    }

    /** Ordre stable, sans doublon. */
    fun criteres(choix: Set<String>): List<CritereAudience> =
        PUBLICS.map { it.first }.filter { it in choix }.map { CritereAudience(type = it) }

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    fun erreur(titre: String, corps: String, choix: Set<String>): String? = when {
        titre.isBlank() -> "Saisissez un titre."
        longueur(titre.trim()) > TITRE_MAX -> "Le titre dépasse $TITRE_MAX caractères."
        corps.isBlank() -> "Saisissez le texte de la note."
        longueur(corps.trim()) > CORPS_MAX -> "Le texte dépasse $CORPS_MAX caractères."
        criteres(choix).isEmpty() -> "Choisissez au moins un public."
        else -> null
    }

    fun resume(a: ApercuNote): String = when (a.nbDestinataires) {
        0 -> "Aucun destinataire : changez le public."
        1 -> "1 destinataire"
        else -> "${a.nbDestinataires} destinataires"
    }

    fun intention(brouillon: String?, titre: String, corps: String, choix: Set<String>) =
        "note:${brouillon ?: "-"}:${criteres(choix).joinToString(",") { it.type }}\u001F${titre.trim()}\u001F${corps.trim()}"
}

/** `POST /publications` : crée le brouillon ; rien n'est diffusé. */
suspend fun ApiClient.creerNoteService(titre: String, corps: String, choix: Set<String>, cle: String? = null): BrouillonNote =
    post(
        NoteService.CHEMIN,
        json.encodeToString(NouvelleNote.serializer(), NouvelleNote(titre.trim(), corps.trim(), NoteService.criteres(choix))),
        BrouillonNote.serializer(),
        cle = cle,
    )

/** `PUT /publications/{id}` : reprend le brouillon après un aperçu. */
suspend fun ApiClient.modifierNoteService(id: String, titre: String, corps: String, choix: Set<String>, cle: String? = null): BrouillonNote =
    put(
        "${NoteService.CHEMIN}/${ApiClient.seg(id)}",
        json.encodeToString(ModificationNote.serializer(), ModificationNote(titre.trim(), corps.trim(), NoteService.criteres(choix))),
        BrouillonNote.serializer(),
        cle = cle,
    )

suspend fun ApiClient.apercuNoteService(id: String): ApercuNote =
    post("${NoteService.CHEMIN}/${ApiClient.seg(id)}/apercu", "{}", ApercuNote.serializer())

/** Publication : uniquement après confirmation explicite, avec les chiffres de l'aperçu affiché. */
suspend fun ApiClient.publierNoteService(id: String, a: ApercuNote, cle: String? = null): BrouillonNote =
    post(
        "${NoteService.CHEMIN}/${ApiClient.seg(id)}/publier",
        json.encodeToString(ConfirmationNote.serializer(), ConfirmationNote(a.empreinte, a.nbDestinataires)),
        BrouillonNote.serializer(),
        cle = cle,
    )

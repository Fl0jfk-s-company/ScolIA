package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Informations de l'établissement : lecture et accusé (socle 17, AN1a) ----------
// Source : `ent-db/src/publications.rs` (`PublicationFil`), routes `GET /publications/fil` (ce qui a été adressé au compte,
// jamais un identifiant libre) et `POST /publications/{id}/lue` (accusé de lecture, posé à l'ouverture explicite par la
// personne). **Lecture seule** hors accusé : rédiger, cibler et publier restent sur le web. Aucun cache hors ligne.

@Serializable
data class PublicationFil(
    val id: String,
    val nature: String = "annonce",
    val statut: String = "publiee",
    val version: Int = 1,
    val epinglee: Boolean = false,
    val importance: String = "normale",
    val titre: String = "",
    val chapeau: String? = null,
    val corps: String = "",
    @SerialName("publiee_le") val publieeLe: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
    val lue: Boolean = false,
    // AN3 : prise de connaissance demandée par l'auteur, faite pour cette version, échéance (jour ISO).
    @SerialName("prise_requise") val priseRequise: Boolean = false,
    @SerialName("prise_faite") val priseFaite: Boolean = false,
    @SerialName("prise_echeance") val priseEcheance: String? = null,
)

@Serializable
data class AccuseLecture(val lue: Boolean = true)

/** Réponse de `POST /publications/{id}/prise-de-connaissance` : version prise et horodatage du geste. */
@Serializable
data class PriseConnaissance(
    val version: Int = 1,
    @SerialName("pris_le") val prisLe: String? = null,
)

/** Logique d'écran pure (testée hors Android). Le serveur décide de l'audience ; l'appli affiche et pose l'accusé. */
object Annonces {
    const val CHEMIN_FIL = "/publications/fil"

    fun lue(id: String) = "/publications/${ApiClient.seg(id)}/lue"

    fun priseDeConnaissance(id: String) = "/publications/${ApiClient.seg(id)}/prise-de-connaissance"

    /** Prise de connaissance demandée et pas encore faite pour cette version (une correction de fond la rend à refaire). */
    fun priseAFaire(p: PublicationFil): Boolean = p.priseRequise && !p.priseFaite

    /** Ce que dit l'écran : à faire (avec l'échéance), faite, ou rien quand elle n'est pas demandée. */
    fun libellePrise(p: PublicationFil): String? = when {
        !p.priseRequise -> null
        p.priseFaite -> "Prise de connaissance faite"
        else -> date(p.priseEcheance)?.let { "Prise de connaissance à faire avant le $it" } ?: "Prise de connaissance à faire"
    }

    fun nonPrises(l: List<PublicationFil>): Int = l.count { priseAFaire(it) }

    /** Épinglées d'abord, puis les plus récentes ; ordre stable (identifiant) à date égale. */
    fun ordonner(l: List<PublicationFil>): List<PublicationFil> =
        l.sortedWith(compareByDescending<PublicationFil> { it.epinglee }.thenByDescending { it.publieeLe ?: "" }.thenBy { it.id })

    fun nonLues(l: List<PublicationFil>): Int = l.count { !it.lue }

    fun resume(l: List<PublicationFil>): String = when (val n = nonLues(l)) {
        0 -> if (l.isEmpty()) "Aucune information pour le moment." else "Tout est lu."
        1 -> "1 information non lue"
        else -> "$n informations non lues"
    }

    fun libelleNature(n: String): String = when (n) {
        "actualite" -> "Actualité"
        "lettre" -> "Lettre"
        "campagne" -> "Campagne"
        "avis_organisation" -> "Avis d'organisation"
        "note_service" -> "Note de service"
        "representants" -> "Représentants"
        "partenaire" -> "Partenaire"
        else -> "Annonce"
    }

    /** `05/03/2026` ; `null` sans date. */
    fun date(iso: String?): String? =
        iso?.take(10)?.split('-')?.takeIf { it.size == 3 }?.let { "${it[2]}/${it[1]}/${it[0]}" }

    fun detail(p: PublicationFil): String = buildList {
        if (p.epinglee) add("épinglée")
        if (p.importance == "importante") add("importante")
        add(libelleNature(p.nature))
        date(p.publieeLe)?.let { add(it) }
        if (!p.lue) add("non lue")
        if (priseAFaire(p)) add("à accuser")
    }.joinToString(" · ")

    /** Chapeau d'abord, puis le corps ; les lignes vides en trop sont retirées. */
    fun texte(p: PublicationFil): String =
        listOfNotNull(p.chapeau?.trim()?.takeIf { it.isNotEmpty() }, p.corps.trim().takeIf { it.isNotEmpty() })
            .joinToString("\n\n").replace(Regex("\n{3,}"), "\n\n")
}

/** `GET /publications/fil` : les informations adressées à ce compte. */
suspend fun ApiClient.filAnnonces(): List<PublicationFil> =
    get(Annonces.CHEMIN_FIL, ListSerializer(PublicationFil.serializer()))

/** `POST /publications/{id}/lue` : accusé de lecture (idempotent côté serveur ; clé rejouée en cas de doute). */
suspend fun ApiClient.accuserLecture(id: String, cle: String? = null): AccuseLecture =
    post(Annonces.lue(id), "{}", AccuseLecture.serializer(), cle = cle)

/** `POST /publications/{id}/prise-de-connaissance` : le geste, horodaté par le serveur (idempotent tant qu'aucune correction de fond). */
suspend fun ApiClient.prendreConnaissance(id: String, cle: String? = null): PriseConnaissance =
    post(Annonces.priseDeConnaissance(id), "{}", PriseConnaissance.serializer(), cle = cle)

/** Informations (socle 17) : le fil des publications adressées à la personne. Tous les profils. */
val MODULE_ANNONCES = Module("ANNONCES", "Informations", 199, "message")

val DECLARATION_ANNONCES = declarer(MODULE_ANNONCES) { true }

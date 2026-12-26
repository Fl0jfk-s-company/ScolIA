package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Voyages et sorties (socle 42 ; mobile famille et encadrant) ----------
// Sources : `ent-db/src/voyages_repo.rs` (`VoyageFamille`, `SortieResume`, `SortieDetail`), `voyages_argent_repo.rs`
// (`MaPart`) et `voyages_journal_repo.rs` (`JournalFamille`). Le serveur décide de tout : qui voit quoi, quelles
// commandes sont permises. Côté famille : « mon enfant » seulement, jamais un autre participant. L'argent, la
// validation et la liste des participants restent sur le web. Les gestes du fil, de la carte d'assistance, de l'espace
// famille et du suivi des signatures sont dans `VoyagesGestes.kt`. Les photos du journal ne sont lues qu'à la demande,
// en mémoire (aucune copie sur l'appareil). Rien n'est gardé hors ligne (`/voyages/`).

@Serializable
data class EcheanceVoyage(val date: String, val centimes: Long = 0)

@Serializable
data class VersementVoyage(
    val id: String,
    val sens: String = "",
    val moyen: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("date_valeur") val dateValeur: String = "",
)

/** `GET /voyages/{id}/argent/mes-versements` : **ma** part et **mes** versements (jamais ceux d'une autre famille). */
@Serializable
data class MaPartVoyage(
    @SerialName("participant_id") val participantId: String,
    @SerialName("eleve_prenom") val elevePrenom: String,
    @SerialName("part_centimes") val partCentimes: Long = 0,
    @SerialName("verse_centimes") val verseCentimes: Long = 0,
    @SerialName("aides_centimes") val aidesCentimes: Long = 0,
    @SerialName("reste_centimes") val resteCentimes: Long = 0,
    val etat: String = "",
    val echeances: List<EcheanceVoyage> = emptyList(),
    val versements: List<VersementVoyage> = emptyList(),
)

@Serializable
data class PhotoJournal(val id: String, val nom: String = "", val taille: Int = 0)

@Serializable
data class PublicationJournal(
    val id: String,
    /** Nature de la publication (`texte`, `photo`, `point`…). */
    val type: String = "",
    @SerialName("nature_point") val naturePoint: String? = null,
    val texte: String = "",
    @SerialName("publiee_le") val publieeLe: String = "",
    val photos: List<PhotoJournal> = emptyList(),
    /** Vue de l'équipe seulement. */
    val retiree: Boolean? = null,
    /** Vue de l'équipe seulement : photos non montrées aux familles, faute de consentement. */
    @SerialName("photos_masquees") val photosMasquees: Long? = null,
)

/** `GET /voyages/journal-famille` : le journal des voyages de mes enfants (« L'équipe du voyage », aucun nom). */
@Serializable
data class JournalVoyageFamille(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    val debut: String,
    val fin: String,
    val auteur: String = "",
    val publications: List<PublicationJournal> = emptyList(),
)

/** `GET /voyages` : la liste minimale ; le détail n'est rendu qu'à qui y a droit. */
@Serializable
data class VoyageResume(
    val id: String,
    val reference: String = "",
    val titre: String,
    val debut: String,
    val fin: String,
    val destination: String = "",
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    val nature: String = "",
    val etat: String = "",
    @SerialName("porteur_nom") val porteurNom: String? = null,
    @SerialName("nb_inscrits") val nbInscrits: Long? = null,
    @SerialName("acces_detail") val accesDetail: Boolean = false,
    @SerialName("est_porteur") val estPorteur: Boolean = false,
)

@Serializable
data class EncadrantVoyage(val id: String, val nom: String, val prenom: String? = null, val role: String = "")

@Serializable
data class SortieVoyage(
    val id: String,
    val reference: String = "",
    val titre: String,
    val objectifs: String? = null,
    val destination: String = "",
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    val debut: String,
    val fin: String,
    val etat: String = "",
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("consignes_transport") val consignesTransport: String? = null,
)

@Serializable
data class AccesVoyage(val porteur: Boolean = false, val encadrant: Boolean = false, val detail: Boolean = false)

/** `GET /voyages/{id}` (lecture : le mobile n'envoie aucune commande d'état). */
@Serializable
data class DetailVoyage(
    val sortie: SortieVoyage,
    @SerialName("porteur_nom") val porteurNom: String = "",
    val encadrants: List<EncadrantVoyage> = emptyList(),
    @SerialName("nb_inscrits") val nbInscrits: Long = 0,
    val acces: AccesVoyage = AccesVoyage(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Voyages {
    const val PREFIXE_CHEMINS = "/voyages/"

    /** Voyages et sorties du personnel : ceux que je porte ou que j'encadre, à venir (lecture ; le serveur juge le détail). */
    val MODULE = Module("VOYAGES", "Voyages", 183, "calendrier")

    /** Ma part et le journal des voyages de mes enfants (élève, famille) ; la liste des sorties reste dans « Sorties et voyages ». */
    val MODULE_MA_PART = Module("MA_PART_VOYAGE", "Voyages : ma part et journal", 184, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("voyages.annuaire") }

    val DECLARATION_MA_PART: DeclarationModule = declarer(MODULE_MA_PART) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    fun libelleEtat(e: String): String = when (e) {
        "brouillon" -> "Brouillon"
        "soumise" -> "Soumise"
        "a_completer" -> "À compléter"
        "preparation" -> "En préparation"
        "a_signer" -> "À signer"
        "budget_a_valider" -> "Budget à valider"
        "vote" -> "Au vote"
        "a_autoriser" -> "À autoriser"
        "ouverte" -> "Inscriptions ouvertes"
        "prete" -> "Prête"
        "en_cours" -> "En cours"
        "rentree" -> "Rentrée"
        "close" -> "Close"
        "refusee" -> "Refusée"
        "annulee" -> "Annulée"
        else -> e
    }

    /** `150050` devient `1 500,50 €`. */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val abs = kotlin.math.abs(centimes)
        val entier = (abs / 100).toString().reversed().chunked(3).joinToString(" ").reversed()
        return "$signe$entier,${"%02d".format(abs % 100)} €"
    }

    /** `2026-12-05T08:30:00Z` devient `05/12/2026 à 8 h 30` (heure du serveur, en UTC). */
    fun jourHeure(iso: String): String {
        if (iso.length < 16) return iso
        val h = iso.substring(11, 13).toIntOrNull() ?: return iso
        val m = iso.substring(14, 16)
        return "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)} à ${if (m == "00") "$h h" else "$h h $m"}"
    }

    fun periode(debut: String, fin: String): String {
        val j = { s: String -> if (s.length >= 10) "${s.substring(8, 10)}/${s.substring(5, 7)}/${s.substring(0, 4)}" else s }
        return if (debut.take(10) == fin.take(10)) j(debut) else "du ${j(debut)} au ${j(fin)}"
    }

    fun lieu(destination: String, libelle: String?): String = libelle?.takeIf { it.isNotBlank() } ?: destination

    /** Part restante à régler : rien à demander quand le reste est nul ou négatif. */
    fun resteAPayer(p: MaPartVoyage): Long = maxOf(0, p.resteCentimes)

    fun libelleReste(p: MaPartVoyage): String = when {
        p.partCentimes == 0L -> "Aucun montant dû"
        p.resteCentimes <= 0 -> "Soldé"
        else -> "Reste ${euros(p.resteCentimes)}"
    }

    /** Prochaine échéance, si le reste est positif. */
    fun prochaineEcheance(p: MaPartVoyage, aujourdhui: String): EcheanceVoyage? =
        if (p.resteCentimes <= 0) null else p.echeances.sortedBy { it.date }.firstOrNull { it.date >= aujourdhui }

    /** Les photos se chargent à la demande, publication par publication. */
    fun libelleVoirPhotos(p: PublicationJournal): String? =
        p.photos.size.takeIf { it > 0 }?.let { if (it > 1) "Voir les $it photos" else "Voir la photo" }

    /** Voyages que je porte ou que j'encadre, d'abord. */
    fun mesVoyagesDabord(l: List<VoyageResume>): List<VoyageResume> = l.sortedWith(compareByDescending<VoyageResume> { it.estPorteur }.thenBy { it.debut })

    fun libelleRoleEncadrant(r: String): String = when (r) {
        "accompagnateur" -> "Accompagnateur"
        "porteur" -> "Porteur"
        "infirmier" -> "Infirmier"
        "direction" -> "Direction"
        else -> r.replaceFirstChar { it.uppercase() }
    }
}

// ---------- Appels ----------

suspend fun ApiClient.partVoyage(sortieId: String): List<MaPartVoyage> =
    get("/voyages/${ApiClient.seg(sortieId)}/argent/mes-versements", ListSerializer(MaPartVoyage.serializer()))

suspend fun ApiClient.journalVoyagesFamille(): List<JournalVoyageFamille> =
    get("/voyages/journal-famille", ListSerializer(JournalVoyageFamille.serializer()))

suspend fun ApiClient.voyagesAVenir(): List<VoyageResume> =
    get("/voyages?mes=true&a_venir=true", ListSerializer(VoyageResume.serializer()))

suspend fun ApiClient.detailVoyage(id: String): DetailVoyage = get("/voyages/${ApiClient.seg(id)}", DetailVoyage.serializer())

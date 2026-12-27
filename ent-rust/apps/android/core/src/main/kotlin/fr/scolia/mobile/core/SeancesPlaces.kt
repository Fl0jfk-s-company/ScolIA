package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Inscriptions aux séances à places, familles et élèves (socle 19, AG6) ----------
// Sources : `ent-types/src/agenda_sessions.rs`, `ent-api/src/agenda_sessions.rs`, règles dans `ent-db/src/agenda_sessions.rs`.
// Préparer, ouvrir, pointer : web. Rien gardé sur le téléphone.

@Serializable
data class SeanceResume(
    val id: String,
    val titre: String,
    val statut: String,
    @SerialName("prochain_jour") val prochainJour: String? = null,
    @SerialName("places_restantes") val placesRestantes: Long = 0,
)

@Serializable
data class ListeSeances(val sessions: List<SeanceResume>)

@Serializable
data class CreneauSeance(
    val id: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val lieu: String? = null,
    val capacite: Long,
    val prises: Long = 0,
    val annule: Boolean = false,
    @SerialName("motif_annulation") val motifAnnulation: String? = null,
    val passe: Boolean = false,
)

@Serializable
data class EleveSeance(@SerialName("eleve_id") val eleveId: String, val nom: String)

@Serializable
data class InscriptionSeance(
    val id: String,
    @SerialName("creneau_id") val creneauId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val statut: String,
    val accompagnants: Int = 0,
)

@Serializable
data class SeanceDetail(
    val id: String,
    val titre: String,
    val description: String? = null,
    val statut: String,
    @SerialName("limite_le") val limiteLe: String? = null,
    @SerialName("accompagnants_max") val accompagnantsMax: Int = 0,
    @SerialName("motif_annulation") val motifAnnulation: String? = null,
    @SerialName("je_peux_inscrire") val jePeuxInscrire: Boolean = false,
    val creneaux: List<CreneauSeance> = emptyList(),
    val eleves: List<EleveSeance> = emptyList(),
    val inscriptions: List<InscriptionSeance> = emptyList(),
)

@Serializable
data class DemandeInscriptionSeance(@SerialName("eleve_id") val eleveId: String, val accompagnants: Int)

object SeancesPlaces {
    val MODULE = Module("SEANCES_PLACES", "Inscriptions aux séances", 88, "liste")

    /** Familles et élèves : le serveur ne liste que les séances ouvertes à leurs élèves. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }

    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM yyyy", Locale.FRANCE)

    fun jour(j: String): String = runCatching { JOUR.format(LocalDate.parse(j)) }.getOrDefault(j)

    private fun heure(h: String) = h.take(5).replace(':', 'h')

    fun quand(c: CreneauSeance): String = "${jour(c.jour)} · ${heure(c.heureDebut)}–${heure(c.heureFin)}"

    fun places(c: CreneauSeance): String = when (val n = (c.capacite - c.prises).coerceAtLeast(0)) {
        0L -> "Complet (liste d'attente)"
        1L -> "1 place"
        else -> "$n places"
    }

    fun libelleStatut(s: String) = if (s == "attente") "Sur liste d'attente" else "Inscrit(e)"

    /** Inscription de cet élève sur la séance (une par personne qui inscrit), ou `null`. */
    fun inscriptionDe(d: SeanceDetail, eleveId: String?): InscriptionSeance? = d.inscriptions.firstOrNull { it.eleveId == eleveId }

    /** Le bouton « Inscrire » n'a de sens que sur un créneau à venir, pour un élève pas encore inscrit. */
    fun peutInscrire(d: SeanceDetail, c: CreneauSeance, eleveId: String?): Boolean =
        d.jePeuxInscrire && !c.annule && !c.passe && eleveId != null && inscriptionDe(d, eleveId) == null

    fun peutDesinscrire(d: SeanceDetail, i: InscriptionSeance): Boolean =
        d.creneaux.firstOrNull { it.id == i.creneauId }?.passe == false
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.seancesPlaces(): ListeSeances = get("/agenda/sessions", ListeSeances.serializer())

suspend fun ApiClient.seancePlaces(id: String): SeanceDetail = get("/agenda/sessions/${ApiClient.seg(id)}", SeanceDetail.serializer())

suspend fun ApiClient.inscrireSeance(creneauId: String, corps: DemandeInscriptionSeance, cle: String? = null) {
    envoyerSansReponse(
        "POST",
        "/agenda/session-creneaux/${ApiClient.seg(creneauId)}/inscrire",
        json.encodeToString(DemandeInscriptionSeance.serializer(), corps),
        cle,
    )
}

suspend fun ApiClient.desinscrireSeance(inscriptionId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/agenda/session-inscriptions/${ApiClient.seg(inscriptionId)}/annuler", null, cle)
}

package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Mes réunions, côté personnel (socle 19, AG7) ----------
// Sources : `ent-types/src/agenda_reunion.rs`, `ent-api/src/agenda_reunion.rs`, règles dans `ent-db/src/agenda_reunion.rs`.
// Préparer, convoquer, saisir les présences et rédiger : web. Rien gardé sur le téléphone.

@Serializable
data class ReunionResume(
    val id: String,
    @SerialName("type_reunion") val typeReunion: String,
    val titre: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String? = null,
    val etat: String,
)

@Serializable
data class ListeReunions(val reunions: List<ReunionResume>)

@Serializable
data class PointReunion(
    val intitule: String,
    val nature: String,
    @SerialName("rapporteur_nom") val rapporteurNom: String? = null,
    @SerialName("duree_min") val dureeMin: Int? = null,
)

@Serializable
data class ReunionDetail(
    val id: String,
    @SerialName("type_reunion") val typeReunion: String,
    val titre: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    val lieu: String? = null,
    @SerialName("statut_evenement") val statutEvenement: String,
    @SerialName("motif_annulation") val motifAnnulation: String? = null,
    @SerialName("organisateur_nom") val organisateurNom: String? = null,
    @SerialName("secretaire_nom") val secretaireNom: String? = null,
    @SerialName("convoquee_le") val convoqueeLe: String? = null,
    @SerialName("compte_rendu") val compteRendu: String? = null,
    @SerialName("compte_rendu_diffuse_le") val compteRenduDiffuseLe: String? = null,
    val points: List<PointReunion> = emptyList(),
    @SerialName("je_suis_organisateur") val jeSuisOrganisateur: Boolean = false,
    @SerialName("je_peux_emarger") val jePeuxEmarger: Boolean = false,
    @SerialName("ma_presence") val maPresence: String? = null,
)

object Reunions {
    val MODULE = Module("REUNIONS", "Mes réunions", 87, "liste")

    /** Tout le personnel : le serveur ne liste que les réunions qui le concernent. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.PERSONNEL }

    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM yyyy", Locale.FRANCE)

    fun libelleType(t: String) = when (t) {
        "equipe" -> "Réunion d'équipe"
        "conseil_pedagogique" -> "Conseil pédagogique"
        "equipe_educative" -> "Équipe éducative"
        "parents" -> "Réunion avec les familles"
        "instance" -> "Instance"
        else -> "Autre réunion"
    }

    fun libelleEtat(e: String) = when (e) {
        "convoquee" -> "Convoquée"
        "compte_rendu" -> "Compte rendu diffusé"
        "annulee" -> "Annulée"
        else -> "En préparation"
    }

    fun libellePresence(p: String) = when (p) {
        "present" -> "Présent(e)"
        "retard" -> "En retard"
        "excuse" -> "Excusé(e)"
        "absent" -> "Absent(e)"
        else -> "—"
    }

    private fun libelleNature(n: String) = when (n) {
        "debat" -> "Débat"
        "vote" -> "Vote"
        else -> "Information"
    }

    private fun heure(h: String) = h.take(5).replace(':', 'h')

    /** « mardi 12 janvier 2027 · 17h00–18h00 » (heures de l'établissement, telles que reçues). */
    fun quand(jour: String, debut: String?, fin: String? = null): String {
        val j = runCatching { JOUR.format(LocalDate.parse(jour)) }.getOrDefault(jour)
        val h = debut?.let { d -> heure(d) + fin?.let { "–" + heure(it) }.orEmpty() }
        return listOfNotNull(j, h).joinToString(" · ")
    }

    fun point(p: PointReunion): String = buildString {
        append("${p.intitule} (${libelleNature(p.nature)})")
        p.rapporteurNom?.let { append(", $it") }
        p.dureeMin?.let { append(", $it min") }
    }

    /** Convocation reçue ; `null` pour l'organisateur ou tant qu'elle n'est pas envoyée. */
    fun convocation(d: ReunionDetail): String? =
        d.convoqueeLe?.takeUnless { d.jeSuisOrganisateur }?.let { "Convocation reçue le ${MesRendezVous.moment(it)}" }

    /** Signature proposée le jour même (jugé par le serveur), tant que la présence n'est pas acquise. */
    fun peutSigner(d: ReunionDetail): Boolean = d.jePeuxEmarger && d.maPresence !in setOf("present", "retard")

    /** Le brouillon d'un rédacteur n'est pas montré ici : seulement le compte rendu diffusé. */
    fun compteRenduDiffuse(d: ReunionDetail): String? = d.compteRendu?.takeIf { d.compteRenduDiffuseLe != null }
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.mesReunions(): ListeReunions = get("/agenda/reunions", ListeReunions.serializer())

suspend fun ApiClient.reunion(id: String): ReunionDetail = get("/agenda/reunions/${ApiClient.seg(id)}", ReunionDetail.serializer())

suspend fun ApiClient.emargerReunion(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/agenda/reunions/${ApiClient.seg(id)}/emarger", null, cle)
}

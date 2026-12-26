package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Mes rendez-vous (socle 19, AG4) ----------
// Sources : `ent-types/src/agenda.rs`, `ent-api/src/agenda.rs` ; affichage : `ent-web-app/src/modules/agenda/rdv.rs`.
// Le serveur décide des droits, des délais et de ce que chacun voit ; lecture directe, rien gardé sur le téléphone.

@Serializable
data class PropositionRdv(val id: String, val debut: String, val fin: String)

@Serializable
data class RdvIndividuel(
    val id: String,
    @SerialName("eleve_nom") val eleveNom: String? = null,
    val nature: String,
    val restreint: Boolean = false,
    @SerialName("hote_nom") val hoteNom: String? = null,
    val statut: String,
    @SerialName("motif_categorie") val motifCategorie: String,
    val modalite: String,
    @SerialName("salle_libelle") val salleLibelle: String? = null,
    @SerialName("lieu_texte") val lieuTexte: String? = null,
    val debut: String? = null,
    val obligatoire: Boolean = false,
    val propositions: List<PropositionRdv> = emptyList(),
    @SerialName("je_suis_hote") val jeSuisHote: Boolean = false,
    @SerialName("informe_seulement") val informeSeulement: Boolean = false,
    @SerialName("motif_dernier_fait") val motifDernierFait: String? = null,
)

@Serializable
data class HoteRdv(@SerialName("user_id") val userId: String, val nom: String? = null, val role: String)

@Serializable
data class CreneauPropose(val debut: String, val fin: String)

@Serializable
data class CreneauxRdv(val creneaux: List<CreneauPropose>)

@Serializable
data class DemandeRdv(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("hote_user_id") val hoteUserId: String,
    @SerialName("motif_categorie") val motifCategorie: String,
    @SerialName("motif_detail") val motifDetail: String? = null,
    val modalite: String,
    val accessibilite: Boolean = false,
    val interprete: Boolean = false,
)

@Serializable
data class MotifRdv(val motif: String)

@Serializable
data class ChoixCreneauRdv(@SerialName("proposition_id") val propositionId: String)

@Serializable
data class IssueRdv(val issue: String)

/** Un créneau saisi : jour `jj/mm/aaaa`, heures `hh:mm` (heure de Paris). */
data class SaisieCreneauRdv(val jour: String = "", val debut: String = "", val fin: String = "") {
    val vide: Boolean get() = jour.isBlank() && debut.isBlank() && fin.isBlank()
}

/** Boutons proposés sur un rendez-vous (affichage seulement ; le serveur reste juge). */
enum class ActionRdv { CHOISIR, PROPOSER, MARQUER, EMPECHEMENT, REFUSER, ANNULER }

object MesRendezVous {
    val MODULE = Module("MES_RDV", "Mes rendez-vous", 86, "calendrier")

    /** Tous les profils : chacun ne reçoit que ses rendez-vous. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { true }

    val MOTIFS = listOf("resultats", "comportement", "assiduite", "orientation", "organisation", "sante_logistique", "autre")
    val MODALITES = listOf("presentiel", "visio", "telephone")
    const val CRENEAUX_MAX = 3

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM yyyy 'à' HH'h'mm", Locale.FRANCE).withZone(PARIS)

    fun libelleStatut(s: String) = when (s) {
        "demande" -> "Demande envoyée"
        "propose" -> "Créneaux proposés"
        "confirme" -> "Confirmé"
        "honore" -> "Tenu"
        "non_venu" -> "Non venu"
        "annule" -> "Annulé"
        "refuse" -> "Refusé"
        "a_revoir" -> "À revoir"
        else -> "—"
    }

    fun libelleNature(n: String) = when (n) {
        "scolaire" -> "Rendez-vous scolaire"
        "vie_scolaire" -> "Vie scolaire"
        "direction" -> "Direction"
        "orientation" -> "Orientation"
        "convocation" -> "Convocation"
        "psychologue" -> "Psychologue"
        "infirmerie" -> "Infirmerie"
        "social" -> "Service social"
        "disciplinaire" -> "Entretien disciplinaire"
        "protection" -> "Protection de l'enfance"
        else -> "Rendez-vous"
    }

    fun libelleMotif(m: String) = when (m) {
        "resultats" -> "Résultats"
        "comportement" -> "Comportement"
        "assiduite" -> "Assiduité"
        "orientation" -> "Orientation"
        "organisation" -> "Organisation"
        "sante_logistique" -> "Santé (logistique)"
        else -> "Autre motif"
    }

    fun libelleModalite(m: String) = when (m) {
        "presentiel" -> "En présentiel"
        "visio" -> "En visio"
        "telephone" -> "Par téléphone"
        else -> "Modalité à préciser"
    }

    fun libelleRoleHote(r: String) = when (r) {
        "prof" -> "professeur"
        "cpe" -> "vie scolaire"
        "direction" -> "direction"
        "administratif" -> "secrétariat"
        "infirmerie" -> "infirmerie"
        else -> "établissement"
    }

    fun libelleHote(h: HoteRdv) = "${h.nom.orEmpty()} (${libelleRoleHote(h.role)})".trim()

    /** Date et heure à Paris ; la chaîne reçue si elle est illisible. */
    fun moment(iso: String): String = runCatching { FORMAT.format(Instant.parse(iso)) }.getOrDefault(iso)

    /** Vide pour une personne simplement informée (R-AG12). */
    fun horaire(r: RdvIndividuel): String = if (r.informeSeulement) "" else r.debut?.let(::moment).orEmpty()

    fun titre(r: RdvIndividuel) = listOfNotNull(libelleNature(r.nature), r.eleveNom?.ifBlank { null }).joinToString(" · ")

    fun detail(r: RdvIndividuel): String = listOfNotNull(
        r.hoteNom?.let { "Avec $it" },
        libelleMotif(r.motifCategorie),
        libelleModalite(r.modalite),
        r.salleLibelle ?: r.lieuTexte,
    ).joinToString(" · ")

    fun attendMonChoix(r: RdvIndividuel) =
        r.statut == "propose" && !r.jeSuisHote && !r.informeSeulement && r.propositions.isNotEmpty()

    fun attendMesCreneaux(r: RdvIndividuel) = r.jeSuisHote && (r.statut == "demande" || r.statut == "a_revoir")

    private fun clos(r: RdvIndividuel) = r.statut in setOf("annule", "refuse", "honore", "non_venu")

    fun actions(r: RdvIndividuel): Set<ActionRdv> {
        if (r.informeSeulement || clos(r)) return emptySet()
        val confirme = r.statut == "confirme"
        return buildSet {
            if (attendMonChoix(r)) add(ActionRdv.CHOISIR)
            if (attendMesCreneaux(r)) add(ActionRdv.PROPOSER)
            if (confirme && r.jeSuisHote) add(ActionRdv.MARQUER)
            if (confirme && !r.jeSuisHote) add(ActionRdv.EMPECHEMENT)
            // Le serveur ne « refuse » qu'une demande reçue ; tout le reste s'annule.
            add(if (r.jeSuisHote && r.statut == "demande") ActionRdv.REFUSER else ActionRdv.ANNULER)
        }
    }

    /** Ceux qui attendent une action d'abord, puis confirmés, en attente, clos ; par date dans chaque groupe. */
    fun trier(l: List<RdvIndividuel>): List<RdvIndividuel> {
        fun rang(r: RdvIndividuel) = when {
            attendMonChoix(r) || attendMesCreneaux(r) -> 0
            r.statut == "confirme" -> 1
            r.statut in setOf("demande", "propose", "a_revoir") -> 2
            else -> 3
        }
        return l.sortedWith(compareBy<RdvIndividuel> { rang(it) }.thenBy { d -> d.debut?.let { runCatching { Instant.parse(it) }.getOrNull() } })
    }

    /** Message si le motif manque ou est trop long, sinon `null`. */
    fun erreurMotif(r: RdvIndividuel, action: ActionRdv, motif: String): String? {
        val obligatoire = action == ActionRdv.REFUSER || action == ActionRdv.EMPECHEMENT || (action == ActionRdv.ANNULER && r.jeSuisHote)
        return when {
            obligatoire && motif.isBlank() -> "Indiquez le motif."
            motif.trim().length > 300 -> "Motif : 300 caractères au plus."
            else -> null
        }
    }

    private fun heure(s: String): LocalTime? {
        val m = Regex("""(\d{1,2})[:hH](\d{2})""").matchEntire(s.trim()) ?: return null
        val (h, min) = m.destructured
        return if (h.toInt() < 24 && min.toInt() < 60) LocalTime.of(h.toInt(), min.toInt()) else null
    }

    private fun composer(s: SaisieCreneauRdv): Pair<CreneauPropose?, String?> {
        val jour = Formulaires.dateIso(s.jour)?.let(LocalDate::parse) ?: return null to "Indiquez le jour (jj/mm/aaaa)."
        val d = heure(s.debut) ?: return null to "Heure de début invalide."
        val f = heure(s.fin) ?: return null to "Heure de fin invalide."
        if (!f.isAfter(d)) return null to "La fin doit être après le début."
        fun utc(t: LocalTime) = ZonedDateTime.of(jour, t, PARIS).toInstant().toString()
        return CreneauPropose(utc(d), utc(f)) to null
    }

    /** Message de saisie, ou `null` (les lignes entièrement vides sont ignorées). */
    fun erreurCreneaux(lignes: List<SaisieCreneauRdv>): String? {
        val remplies = lignes.filterNot { it.vide }
        if (remplies.isEmpty()) return "Proposez au moins un créneau."
        if (remplies.size > CRENEAUX_MAX) return "Trois créneaux au plus."
        val composes = remplies.map(::composer)
        composes.firstNotNullOfOrNull { it.second }?.let { return it }
        if (composes.map { it.first!!.debut }.toSet().size != composes.size) return "Deux créneaux commencent à la même heure."
        return null
    }

    fun creneaux(lignes: List<SaisieCreneauRdv>): CreneauxRdv? =
        if (erreurCreneaux(lignes) != null) null else CreneauxRdv(lignes.filterNot { it.vide }.map { composer(it).first!! })

    fun demande(
        eleveId: String, hoteUserId: String?, motif: String, detail: String, modalite: String,
        accessibilite: Boolean, interprete: Boolean,
    ): DemandeRdv? = hoteUserId?.let {
        DemandeRdv(eleveId, it, motif, detail.trim().ifEmpty { null }, modalite, accessibilite, interprete)
    }
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.mesRendezVous(): List<RdvIndividuel> = get("/agenda/rdv", ListSerializer(RdvIndividuel.serializer()))

suspend fun ApiClient.hotesRdv(eleveId: String): List<HoteRdv> =
    get("/agenda/rdv/hotes?eleve_id=${ApiClient.q(eleveId)}", ListSerializer(HoteRdv.serializer()))

suspend fun ApiClient.demanderRdv(corps: DemandeRdv, cle: String? = null) {
    envoyerSansReponse("POST", "/agenda/rdv/demandes", json.encodeToString(DemandeRdv.serializer(), corps), cle)
}

private suspend fun ApiClient.gesteRdv(id: String, geste: String, corps: String, cle: String?) {
    envoyerSansReponse("POST", "/agenda/rdv/${ApiClient.seg(id)}/$geste", corps, cle)
}

suspend fun ApiClient.choisirCreneauRdv(id: String, propositionId: String, cle: String? = null) =
    gesteRdv(id, "choisir", json.encodeToString(ChoixCreneauRdv.serializer(), ChoixCreneauRdv(propositionId)), cle)

suspend fun ApiClient.refuserRdv(id: String, motif: String, cle: String? = null) =
    gesteRdv(id, "refuser", json.encodeToString(MotifRdv.serializer(), MotifRdv(motif.trim())), cle)

suspend fun ApiClient.annulerRdv(id: String, motif: String, cle: String? = null) =
    gesteRdv(id, "annuler", json.encodeToString(MotifRdv.serializer(), MotifRdv(motif.trim())), cle)

suspend fun ApiClient.empechementRdv(id: String, motif: String, cle: String? = null) =
    gesteRdv(id, "empechement", json.encodeToString(MotifRdv.serializer(), MotifRdv(motif.trim())), cle)

/** `issue` : `honore` ou `non_venu`. */
suspend fun ApiClient.marquerRdv(id: String, issue: String, cle: String? = null) =
    gesteRdv(id, "marquer", json.encodeToString(IssueRdv.serializer(), IssueRdv(issue)), cle)

suspend fun ApiClient.proposerCreneauxRdv(id: String, corps: CreneauxRdv, cle: String? = null) =
    gesteRdv(id, "creneaux", json.encodeToString(CreneauxRdv.serializer(), corps), cle)

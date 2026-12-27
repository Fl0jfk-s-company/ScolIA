package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Ouverture de l'ENT (socle 28, MS2, MS3, MS9, MS12) ----------
// Source : `SessionPortail` (`ent-types/src/portail_perso.rs`), route `GET /portail/session`. Une porte fermée remplace l'appli par une
// page d'information ; un module fermé quitte le menu ; un contrat suspendu met tout en lecture seule. Le serveur refuse de toute façon.

@Serializable
data class RegimeModule(val code: String = "", val regime: String = "")

@Serializable
data class EtatModules(
    val fermes: List<String> = emptyList(),
    val regimes: List<RegimeModule> = emptyList(),
    @SerialName("lecture_seule") val lectureSeule: Boolean = false,
)

@Serializable
data class PorteFermee(val message: String = "", @SerialName("prevue_le") val prevueLe: String? = null)

@Serializable
data class SessionPortail(
    val modules: EtatModules = EtatModules(),
    @SerialName("porte_fermee") val porteFermee: PorteFermee? = null,
    val service: BandeauService? = null,
)

object Ouverture {
    const val LECTURE_SEULE = "Lecture seule : le contrat de l'établissement est suspendu. Vos données restent consultables."
    private const val DOUBLON = "Doublon : l'outil officiel fait foi. Ce qui est saisi ici sert à comparer."
    private const val SUIVI = "Suivi : ScolIA calcule pour information, sans effet officiel."

    /** Écrans de l'appli par module du serveur ; un écran absent d'ici fait partie du cœur. */
    private val ECRANS: Map<String, List<String>> = mapOf(
        "cdi" to listOf("CDI", "CDI_COMPTOIR"),
        "conseils" to listOf("CONSEILS_CLASSE", "CONSEILS_SEANCE"),
        "orientation" to listOf("ORIENTATION"),
        "examens" to listOf("EXAMENS", "EXAMENS_CENTRE", "MES_CONVOCATIONS", "SURVEILLANCE_EXAMEN"),
        "stages" to listOf("STAGES", "CONVENTIONS_STAGE"),
        "apprentissage" to listOf("APPRENTISSAGE"),
        "postbac" to listOf("COLLES", "MON_BTS", "MON_COLLOSCOPE"),
        "internat" to listOf("INTERNAT_FAMILLE", "INTERNAT_INSTALLATION", "INTERNAT_NUIT", "INTERNAT_VOEUX"),
        "restauration" to listOf("CANTINE", "REPAS"),
        "transports" to listOf("TRANSPORT"),
        "periscolaire" to listOf("PERISCOLAIRE", "ACTIVITES_ENFANT"),
        "voyages" to listOf("VOYAGES", "ENGAGEMENT_VOYAGE", "MA_PART_VOYAGE"),
        "materiel" to listOf("MATERIEL"),
        "rencontres" to listOf("RENCONTRES"),
        "partenariats" to listOf("PARTENARIATS"),
        "instances" to listOf("INSTANCES"),
        "bourses" to listOf("BOURSES"),
        "facturation" to listOf("FACTURES", "PLANS_PAIEMENT", "PORTE_MONNAIE", "PRELEVEMENTS", "REPARTITIONS_PAIEMENT", "RELANCES_FAMILLES", "MES_RECUS"),
        "comptabilite" to listOf("DEMANDES_ACHAT", "FACTURES_A_VISER", "PHOTO_FACTURE", "RECEPTIONS_ACHATS", "REGIE_AVANCES", "NOTES_FRAIS"),
        "paie" to listOf("ARRET_PAIE"),
        "assistant" to listOf("ASSISTANT_IA"),
        "discipline" to listOf("FILE_DISCIPLINE", "DISCIPLINE_FAMILLE", "SIGNALER"),
        "cahier" to listOf("AGENDA", "FIN_SEANCE"),
    )
    private val EVALUATIONS = listOf("NOTES", "SAISIE_NOTES", "BULLETINS", "APPRECIATIONS", "RELEVE", "REVISIONS_NOTES", "EVALUATIONS_NON_PUBLIEES")
    private val ASSIDUITE = listOf("APPEL", "ABSENCES", "VERIFICATION_APPELS", "RETARDS", "DOSSIER_ASSIDUITE")

    fun moduleServeur(ecran: String): String? = when (ecran) {
        in EVALUATIONS -> "evaluations"
        in ASSIDUITE -> "assiduite"
        else -> ECRANS.entries.firstOrNull { ecran in it.value }?.key
    }

    /** L'espace de la personne sans les écrans des modules fermés. Rien de lu : rien n'est retiré. */
    fun appliquer(e: Espace, s: SessionPortail?): Espace {
        val fermes = s?.modules?.fermes.orEmpty()
        if (fermes.isEmpty()) return e
        return e.copy(modules = e.modules.filter { moduleServeur(it.name) !in fermes })
    }

    /** Rappel en tête d'écran : lecture seule d'abord, puis le régime du module. */
    fun bandeau(ecran: String, s: SessionPortail?): String? {
        val m = s?.modules ?: return null
        if (m.lectureSeule) return LECTURE_SEULE
        val code = moduleServeur(ecran) ?: return null
        return when (m.regimes.firstOrNull { it.code == code }?.regime) {
            "doublon" -> DOUBLON
            "suivi" -> SUIVI
            else -> null
        }
    }

    fun datePrevue(p: PorteFermee): String? = AFaire.echeance(p.prevueLe)?.let { "Date prévue : $it." }
}

suspend fun ApiClient.sessionPortail(): SessionPortail = get("/portail/session", SessionPortail.serializer())

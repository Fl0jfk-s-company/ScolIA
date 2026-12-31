package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Aide et état du service (socle 28, MS9 et MS10) ----------
// Sources : `ent-types/src/aide.rs` et `etat_service.rs` ; routes `/aide*` et `/etat-service*`. Les fiches viennent du serveur, choisies
// pour le profil : l'appli n'en garde aucune. L'état du service n'est jamais mis en cache (une vieille panne tromperait).

@Serializable
data class FicheAide(
    val code: String,
    val titre: String = "",
    val etapes: List<String> = emptyList(),
    val astuce: String? = null,
    val lue: Boolean = false,
)

@Serializable
data class NouveauteAide(val version: String, val le: String = "", val notes: List<String> = emptyList(), val vue: Boolean = false)

/** Les taux de prise en main, pour la direction, se lisent sur le web. */
@Serializable
data class VueAide(
    val parcours: List<FicheAide> = emptyList(),
    val fiches: List<FicheAide> = emptyList(),
    val nouveautes: List<NouveauteAide> = emptyList(),
)

@Serializable
data class MarquerAide(val code: String, val fait: Boolean)

@Serializable
data class BandeauService(val titre: String = "", val panne: Boolean = false)

@Serializable
data class PointIncident(val texte: String = "", val le: String = "")

@Serializable
data class IncidentService(
    val id: String,
    val titre: String = "",
    val composant: String = "",
    val gravite: String = "",
    @SerialName("debut_le") val debutLe: String = "",
    @SerialName("fin_le") val finLe: String? = null,
    @SerialName("compte_rendu") val compteRendu: String? = null,
    val points: List<PointIncident> = emptyList(),
)

@Serializable
data class MaintenanceService(
    val id: String,
    val description: String = "",
    @SerialName("debut_le") val debutLe: String = "",
    @SerialName("fin_le") val finLe: String = "",
)

@Serializable
data class AvisNonParti(@SerialName("eleve_id") val eleveId: String, val eleve: String = "", val classe: String? = null)

@Serializable
data class AvisNonPartis(
    val total: Long = 0,
    @SerialName("avis_du_jour") val avisDuJour: Long = 0,
    val eleves: List<AvisNonParti> = emptyList(),
)

@Serializable
data class EtatService(
    @SerialName("en_cours") val enCours: List<IncidentService> = emptyList(),
    val maintenances: List<MaintenanceService> = emptyList(),
    val passes: List<IncidentService> = emptyList(),
    val alerte: Boolean = false,
    @SerialName("peut_alerter") val peutAlerter: Boolean = false,
    val avis: AvisNonPartis? = null,
)

@Serializable
data class ReglerAlerteService(val faite: Boolean)

object Aide {
    val MODULE = Module("AIDE", "Aide", 145, "aide")

    /** Tout le monde : une question ou une panne n'attend aucun droit. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { true }

    const val TOUT_VA_BIEN = "Tout fonctionne."
    const val RIEN_TROUVE = "Aucune fiche ne répond. Essayez d'autres mots, ou signalez le problème dans « Mon accueil »."
    const val RIEN_ICI = "Pas de fiche pour cet écran. Toute l'aide est dans « Aide »."

    /** Écran de l'appli → adresse web équivalente, que le serveur relie à ses fiches. Absent d'ici : pas d'aide propre à l'écran. */
    private val ECRANS: Map<String, String> = mapOf(
        "MON_ACCUEIL" to "/web/mon-accueil",
        "NOTIFICATIONS" to "/web/notifications",
        "MESSAGERIE" to "/web/messages",
        "PROFIL" to "/web/securite",
        "DROITS_DONNEES" to "/web/rgpd",
        "CONSULTATIONS_DOSSIER" to "/web/mes-donnees/consultations",
        "VIOLATIONS_OUVERTES" to "/web/rgpd/violations",
        "ABSENCES" to "/web/absences",
        "NOTES" to "/web/evaluations",
        "BULLETINS" to "/web/evaluations",
        "SAISIE_NOTES" to "/web/evaluations",
        "APPRECIATIONS" to "/web/evaluations/appreciations",
        "CONSEILS_CLASSE" to "/web/conseils-classe",
        "AGENDA" to "/web/cahier/agenda",
        "FIN_SEANCE" to "/web/cahier",
        "EDT" to "/web/edt/semaine",
        "FACTURES" to "/web/mes-factures",
        "PRELEVEMENTS" to "/web/mes-prelevements",
        "PORTE_MONNAIE" to "/web/porte-monnaie",
        "MES_COORDONNEES" to "/web/mes-coordonnees",
        "AUTORISATIONS" to "/web/autorisations",
        "REINSCRIPTION" to "/web/reinscription",
        "RENCONTRES" to "/web/rencontres",
        "ACCUEIL_VISITES" to "/web/rendez-vous",
        "PARLER" to "/web/suivi/parler",
        "APPEL" to "/web/appel",
        "MES_ABSENCES" to "/web/personnel/absences",
        "MATERIEL" to "/web/materiel",
        "VOYAGES" to "/web/voyages",
        "VERIFICATION_APPELS" to "/web/assiduite",
        "DOSSIER_ASSIDUITE" to "/web/assiduite",
        "FILE_DISCIPLINE" to "/web/discipline",
        "SIGNALER" to "/web/discipline",
        "VISITEURS" to "/web/visiteurs",
        "REMISE_ELEVE" to "/web/accueil-remise",
        "RELANCES_FAMILLES" to "/web/recouvrement",
        "SUPPORT" to "/web/support",
        "AIDE" to "/web/etat-service",
    )

    fun ecranWeb(module: String): String? = ECRANS[module]

    fun chemin(question: String, ecran: String? = null): String =
        if (ecran != null) "/aide/recherche?ecran=${ApiClient.q(ecran)}" else "/aide/recherche?q=${ApiClient.q(question.trim().take(200))}"

    fun codeNouveaute(version: String) = "nouveautes.$version"

    /** « 3 sur 8 lues » : la prise en main se mesure pour soi, jamais pour un autre. */
    fun avancement(parcours: List<FicheAide>): String = "${parcours.count { it.lue }} sur ${parcours.size} lues"

    fun composant(c: String): String = when (c) {
        "web" -> "ENT sur ordinateur"
        "mobile" -> "Applications mobiles"
        "avis_absence" -> "Avis d'absence"
        "courriels" -> "Courriels"
        "sms" -> "SMS"
        "documents" -> "Documents et fichiers"
        "sauvegardes" -> "Sauvegardes"
        else -> "Service"
    }

    fun gravite(g: String): String = when (g) {
        "panne" -> "Panne"
        "degrade" -> "Service ralenti"
        else -> "Information"
    }

    fun detail(i: IncidentService): String = buildString {
        append(gravite(i.gravite)).append(" · ").append(composant(i.composant))
        append(" · depuis le ").append(ParlerQuelquun.dateHeure(i.debutLe))
        i.finLe?.let { append(", rétabli le ").append(ParlerQuelquun.dateHeure(it)) }
    }

    fun creneau(m: MaintenanceService): String = "Du ${ParlerQuelquun.dateHeure(m.debutLe)} au ${ParlerQuelquun.dateHeure(m.finLe)}"

    /** Avis d'absence qui ne sont pas partis : la famille est à appeler. `null` : rien à dire. */
    fun avis(a: AvisNonPartis?): String? = when {
        a == null || a.total <= 0 -> null
        a.total == 1L -> "1 avis d'absence n'est pas parti aujourd'hui : appelez la famille."
        else -> "${a.total} avis d'absence ne sont pas partis aujourd'hui : appelez les familles."
    }
}

suspend fun ApiClient.aide(): VueAide = get("/aide", VueAide.serializer())

/** Une question en langage courant, ou l'aide d'un écran. */
suspend fun ApiClient.chercherAide(question: String, ecran: String? = null): List<FicheAide> =
    get(Aide.chemin(question, ecran), ListSerializer(FicheAide.serializer()))

suspend fun ApiClient.marquerAide(code: String, fait: Boolean = true) =
    envoyerSansReponse("PUT", "/aide/suivi", json.encodeToString(MarquerAide.serializer(), MarquerAide(code, fait)))

suspend fun ApiClient.etatService(): EtatService = get("/etat-service", EtatService.serializer())

suspend fun ApiClient.reglerAlerteService(active: Boolean) =
    envoyerSansReponse("PUT", "/etat-service/alerte", json.encodeToString(ReglerAlerteService.serializer(), ReglerAlerteService(active)))

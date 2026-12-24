package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Planning de service des personnels ----------
// Sources : `ent-types/src/personnels_planning.rs` et `ent-api` (`/planning/moi`, `/planning/echanges`). Le mobile montre
// ses propres services et répond aux échanges ; la tenue du planning reste sur le web (D-003).

@Serializable
data class ServiceJour(
    @SerialName("poste_id") val posteId: String,
    @SerialName("poste_libelle") val poste: String,
    val jour: String,
    @SerialName("heure_debut") val debut: String,
    @SerialName("heure_fin") val fin: String,
    val absent: Boolean = false,
)

@Serializable
data class EchangeService(
    val id: String,
    val etat: String,
    @SerialName("jour_cede") val jourCede: String,
    @SerialName("jour_rendu") val jourRendu: String? = null,
    @SerialName("demandeur_nom") val demandeur: String = "",
    @SerialName("receveur_nom") val receveur: String = "",
    @SerialName("poste_cede") val posteCede: String = "",
    @SerialName("poste_rendu") val posteRendu: String? = null,
    /** `demandeur`, `receveur`, ou absent (vu en gestion, traité sur le web). */
    @SerialName("ma_place") val maPlace: String? = null,
)

/** Logique d'écran pure (testée hors Android). */
object PlanningService {
    val MODULE = Module("PLANNING_SERVICE", "Mon planning de service", 138, "calendrier")

    /** Tout membre du personnel ; le serveur ne rend que ses propres services. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL }

    fun titre(s: ServiceJour): String = "${MesMissions.jour(s.jour)} : ${s.poste}"

    fun horaire(s: ServiceJour): String = "${s.debut.take(5)} - ${s.fin.take(5)}"

    /** Mes échanges, ceux qui attendent ma réponse d'abord. */
    fun miens(l: List<EchangeService>): List<EchangeService> =
        l.filter { it.maPlace != null }.sortedByDescending { aRepondre(it) }

    fun aRepondre(e: EchangeService): Boolean = e.etat == "demande" && e.maPlace == "receveur"

    fun texte(e: EchangeService): String {
        val base = "${e.demandeur} cède à ${e.receveur} : ${e.posteCede} du ${MesMissions.jour(e.jourCede)}"
        val rendu = e.jourRendu ?: return base
        return "$base, contre ${e.posteRendu.orEmpty()} du ${MesMissions.jour(rendu)}"
    }

    fun etat(e: EchangeService): String = when (e.etat) {
        "demande" -> "Attend la réponse"
        "accepte" -> "Accepté, à valider"
        "valide" -> "Validé"
        "refuse" -> "Refusé"
        else -> "Annulé"
    }
}

// ---------- Appels ----------

suspend fun ApiClient.monPlanningService(du: String, au: String): List<ServiceJour> =
    get("/planning/moi?du=$du&au=$au", ListSerializer(ServiceJour.serializer()))

suspend fun ApiClient.echangesService(): List<EchangeService> =
    get("/planning/echanges", ListSerializer(EchangeService.serializer()))

suspend fun ApiClient.repondreEchangeService(id: String, accepter: Boolean): EchangeService =
    post("/planning/echanges/$id/${if (accepter) "acceptation" else "refus"}", "{}", EchangeService.serializer())

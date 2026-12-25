package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

// ---------- Portes ouvertes et rendez-vous d'inscription (équipe) ----------
// Source : `ent-api/src/accueil_public.rs` et `ent-types/src/accueil_public.rs`. Le mobile porte le jour J : planning,
// pointage, visiteur sans rendez-vous, rendez-vous venus ou non. Le serveur juge les droits.

@Serializable
data class EditionPo(
    val id: String,
    val statut: String,
    val titre: String,
    val jour: String,
    val inscrits: Int = 0,
    val venus: Int = 0,
)

@Serializable
data class VisiteurPo(
    val id: String,
    val nom: String,
    val prenom: String = "",
    val telephone: String = "",
    @SerialName("nb_personnes") val nbPersonnes: Int = 1,
    val statut: String,
)

@Serializable
data class CreneauPo(
    val id: String,
    val cycle: String,
    val heure: String,
    val places: Int,
    val restantes: Int,
    val visiteurs: List<VisiteurPo> = emptyList(),
)

@Serializable
data class PlanningPo(val edition: EditionPo, val creneaux: List<CreneauPo> = emptyList())

@Serializable
data class RdvInscription(
    val id: String,
    val direction: String,
    val debut: String,
    val statut: String,
    @SerialName("eleve_prenom") val elevePrenom: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val niveau: String = "",
    @SerialName("responsable_nom") val responsableNom: String = "",
    val telephone: String = "",
    val fratrie: List<String> = emptyList(),
)

@Serializable
data class VisiteurSansRendezVous(
    @SerialName("creneau_id") val creneauId: String,
    val nom: String,
    val prenom: String = "",
    @SerialName("nb_personnes") val nbPersonnes: Int = 1,
)

@Serializable
data class GesteRdv(val action: String)

/** Logique d'écran pure (testée hors Android). */
object AccueilVisites {
    val MODULE = Module("ACCUEIL_VISITES", "Visites et rendez-vous", 144, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("accueil.visiteurs") || c.a("inscriptions.gerer"))
    }

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val MOMENT: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE d MMMM 'à' HH'h'mm", Locale.FRANCE)

    fun moment(utc: String): String = runCatching { MOMENT.format(Instant.parse(utc).atZone(PARIS)) }.getOrDefault(utc)

    /** L'édition du jour ou la prochaine ; à défaut la dernière passée. Les archives et brouillons sont écartés. */
    fun editionCourante(l: List<EditionPo>, aujourdhui: String): EditionPo? {
        val vivantes = l.filter { it.statut == "ouverte" || it.statut == "close" }
        return vivantes.filter { it.jour >= aujourdhui }.minByOrNull { it.jour } ?: vivantes.maxByOrNull { it.jour }
    }

    fun titreCreneau(c: CreneauPo): String = "${c.heure} · ${c.cycle} · ${c.restantes} place(s) libre(s)"

    /** Le geste proposé sur un visiteur : pointer, ou retirer le pointage ; rien si l'inscription est annulée. */
    fun gestePointage(v: VisiteurPo): String? = when (v.statut) {
        "inscrit" -> "venu"
        "venu" -> "inscrit"
        else -> null
    }
}

private val JSON_VISITES = Json { encodeDefaults = true }

suspend fun ApiClient.editionsPortesOuvertes(): List<EditionPo> =
    get("/portes-ouvertes/gestion/editions", ListSerializer(EditionPo.serializer()))

suspend fun ApiClient.planningPortesOuvertes(id: String): PlanningPo =
    get("/portes-ouvertes/gestion/editions/${ApiClient.seg(id)}/planning", PlanningPo.serializer())

suspend fun ApiClient.pointerVisiteur(id: String, action: String) =
    envoyerSansReponse("POST", "/portes-ouvertes/gestion/visites/${ApiClient.seg(id)}/${ApiClient.seg(action)}", null)

suspend fun ApiClient.ajouterVisiteur(v: VisiteurSansRendezVous) =
    envoyerSansReponse("POST", "/portes-ouvertes/gestion/visites", JSON_VISITES.encodeToString(v))

suspend fun ApiClient.rendezVousInscription(): List<RdvInscription> =
    get("/rdv-inscription/gestion/rendez-vous", ListSerializer(RdvInscription.serializer()))

suspend fun ApiClient.marquerRendezVous(id: String, action: String) =
    envoyerSansReponse("POST", "/rdv-inscription/gestion/rendez-vous/${ApiClient.seg(id)}", JSON_VISITES.encodeToString(GesteRdv(action)))

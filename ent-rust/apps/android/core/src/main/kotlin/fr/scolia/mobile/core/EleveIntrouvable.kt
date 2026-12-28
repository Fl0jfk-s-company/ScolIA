package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Élève introuvable (socle 14) : routes `/accueil/recherches` ----------
// Les alertes sont simulées : rien n'est envoyé. Données d'élève et téléphones : lecture directe, jamais gardées.

@Serializable
data class Recherche(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_label") val eleveLabel: String,
    val origine: String,
    @SerialName("signale_le") val signaleLe: String,
    @SerialName("cloture_le") val clotureLe: String? = null,
    val issue: String? = null,
    @SerialName("compte_rendu") val compteRendu: String? = null,
)

@Serializable
data class LieuConnu(val source: String, val heure: String, val libelle: String)

@Serializable
data class ContactRecherche(val nom: String, val relation: String, val telephone: String? = null, @SerialName("telephone_2") val telephone2: String? = null)

@Serializable
data class ControleRecherche(val code: String, val faite: Boolean)

@Serializable
data class EtapeRecherche(val code: String, val note: String, @SerialName("fait_le") val faitLe: String)

@Serializable
data class RechercheDetail(
    val recherche: Recherche,
    val lieux: List<LieuConnu> = emptyList(),
    val contacts: List<ContactRecherche> = emptyList(),
    val controle: List<ControleRecherche> = emptyList(),
    val etapes: List<EtapeRecherche> = emptyList(),
)

@Serializable
data class RechercheOuverture(@SerialName("eleve_id") val eleveId: String, val origine: String)

@Serializable
data class EtapeSaisie(val code: String, val note: String)

@Serializable
data class ClotureRecherche(val issue: String, @SerialName("compte_rendu") val compteRendu: String)

object EleveIntrouvable {
    val MODULE = Module("ELEVE_INTROUVABLE", "Élève introuvable", 115, "personne")

    /** `accueil.alerte` ou `sorties.controler`, portée établissement. */
    val DECLARATION: DeclarationModule =
        declarer(MODULE, 12) { c -> c.profil == Profil.PERSONNEL && (c.aEtablissement("accueil.alerte") || c.aEtablissement("sorties.controler")) }

    val ORIGINES = listOf("appel" to "Un appel", "portail" to "Le portail", "autre" to "Autre")
    val ETAPES = listOf(
        "verifier_appel" to "Vérifier l'appel et la salle",
        "appeler_infirmerie" to "Appeler l'infirmerie",
        "verifier_sorties" to "Vérifier les sorties",
        "chercher_locaux" to "Chercher dans les locaux",
        "appeler_eleve" to "Appeler l'élève",
        "appeler_responsables" to "Appeler les responsables",
        "prevenir_direction" to "Prévenir la direction",
        "alerte_simulee" to "Alerte simulée (rien n'est envoyé)",
        "appeler_autorites" to "Appeler les autorités",
        "autre" to "Autre",
    )
    val ISSUES = listOf(
        "retrouve" to "Élève retrouvé",
        "sortie_autorisee" to "Sortie autorisée",
        "avec_la_famille" to "Avec sa famille",
        "autorites_saisies" to "Autorités saisies",
        "fausse_alerte" to "Fausse alerte",
    )

    fun libelle(liste: List<Pair<String, String>>, code: String) = liste.firstOrNull { it.first == code }?.second ?: code
}

suspend fun ApiClient.recherchesEleves(): List<Recherche> = get("/accueil/recherches", ListSerializer(Recherche.serializer()))

suspend fun ApiClient.rechercheEleve(id: String): RechercheDetail = get("/accueil/recherches/${ApiClient.seg(id)}", RechercheDetail.serializer())

suspend fun ApiClient.ouvrirRecherche(corps: RechercheOuverture, cle: String? = null): RechercheDetail =
    post("/accueil/recherches", json.encodeToString(RechercheOuverture.serializer(), corps), RechercheDetail.serializer(), cle = cle)

suspend fun ApiClient.noterEtapeRecherche(id: String, corps: EtapeSaisie, cle: String? = null): RechercheDetail =
    post("/accueil/recherches/${ApiClient.seg(id)}/etapes", json.encodeToString(EtapeSaisie.serializer(), corps), RechercheDetail.serializer(), cle = cle)

suspend fun ApiClient.cloreRecherche(id: String, corps: ClotureRecherche, cle: String? = null): RechercheDetail =
    post("/accueil/recherches/${ApiClient.seg(id)}/cloture", json.encodeToString(ClotureRecherche.serializer(), corps), RechercheDetail.serializer(), cle = cle)

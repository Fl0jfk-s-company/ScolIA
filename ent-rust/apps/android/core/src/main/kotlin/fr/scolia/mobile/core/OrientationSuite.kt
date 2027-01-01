package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable

// ---------- Orientation (socle 37), suite : activités et inscription, pointage par l'encadrant, carnet, Parcoursup ----------
// Sources : `ent-api/src/orientation_or2.rs`, `orientation_or4.rs`, `orientation_or7.rs`. Le serveur juge tout.

/** `GET /orientation/eleves/{id}/activites` : une activité proposée à l'élève ou suivie par lui. */
@Serializable
data class ActiviteEleveOrientation(
    val id: String,
    val titre: String,
    val description: String? = null,
    val debut: String,
    val lieu: String? = null,
    val volontaires: Boolean = false,
    /** `volontaire`, `attente`, `imposee` ou rien. */
    val inscription: String? = null,
    val presence: String? = null,
    val complet: Boolean = false,
    val ouverte: Boolean = false,
)

/** `GET /orientation/mes-encadrements` : une activité dont la personne est encadrante. */
@Serializable
data class ActiviteEncadree(val id: String, val titre: String, val debut: String, val lieu: String? = null, val participants: Int = 0)

/** `GET /orientation/activites/{id}/participants`. */
@Serializable
data class ParticipantOrientation(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val inscription: String,
    val presence: String = "inconnue",
)

@Serializable
data class PointageOrientationBody(val presence: String)

@Serializable
data class ModifEntreeCarnetBody(val titre: String, val contenu: String? = null, val visibilite: String, val version: Int)

/** `GET /orientation/parcoursup/voeux` : un vœu que l'élève a choisi de déclarer (toujours facultatif). */
@Serializable
data class VoeuParcoursup(
    val id: String,
    @SerialName("type_formation") val typeFormation: String,
    @SerialName("formation_libelle") val formation: String,
    @SerialName("etablissement_libelle") val etablissement: String? = null,
)

@Serializable
data class NouveauVoeuParcoursupBody(
    @SerialName("type_formation") val typeFormation: String,
    @SerialName("formation_libelle") val formation: String,
    @SerialName("etablissement_libelle") val etablissement: String? = null,
)

/** `GET /orientation/parcoursup/fiche` : la fiche Avenir, rendue seulement à partir de la date nationale. */
@Serializable
data class FicheAvenir(val etat: String, val valeurs: List<ValeurFicheAvenir> = emptyList())

@Serializable
data class ValeurFicheAvenir(val libelle: String, val texte: String? = null)

/** `GET /orientation/parcoursup/fiche/demandes` : les demandes de correction de l'élève, avec la réponse reçue. */
@Serializable
data class DemandeCorrectionFiche(val id: String, val texte: String, val reponse: String? = null)

@Serializable
data class NouvelleDemandeCorrectionBody(val texte: String)

@Serializable
data class AvisChef(
    @SerialName("formation_libelle") val formation: String,
    @SerialName("avis_libelle") val avis: String,
)

object OrientationSuite {
    val PRESENCES = listOf("present" to "Présent", "absent" to "Absent", "excuse" to "Excusé")
    val TYPES_FORMATION = listOf(
        "licence" to "Licence", "but" to "BUT", "bts" to "BTS", "cpge" to "Prépa", "ecole" to "École",
        "apprentissage" to "Apprentissage", "autre" to "Autre",
    )

    fun libellePresence(p: String) = PRESENCES.firstOrNull { it.first == p }?.second ?: "Non pointé"

    fun etatInscription(a: ActiviteEleveOrientation): String = when {
        a.presence == "present" -> "Présent"
        a.presence == "absent" -> "Absent"
        a.presence == "excuse" -> "Excusé"
        a.inscription == "attente" -> "Sur liste d'attente"
        a.inscription == "imposee" -> "Attendu"
        a.inscription != null -> "Inscrit"
        a.complet -> "Complet : liste d'attente ouverte"
        else -> ""
    }

    /** Seul l'élève s'inscrit ou se désinscrit, sur une activité de volontaires qui n'a pas commencé. */
    fun inscriptible(a: ActiviteEleveOrientation, profil: Profil) = profil == Profil.ELEVE && a.volontaires && a.ouverte
}

// ---------- Appels ----------

suspend fun ApiClient.activitesOrientationEleve(eleve: String): List<ActiviteEleveOrientation> =
    get("/orientation/eleves/${ApiClient.q(eleve)}/activites", ListSerializer(ActiviteEleveOrientation.serializer()))

suspend fun ApiClient.inscrireActiviteOrientation(eleve: String, activite: String, inscrire: Boolean, cle: String? = null) {
    val geste = if (inscrire) "inscription" else "retrait"
    envoyerSansReponse("POST", "/orientation/eleves/${ApiClient.seg(eleve)}/activites/${ApiClient.seg(activite)}/$geste", "{}", cle)
}

suspend fun ApiClient.mesEncadrementsOrientation(): List<ActiviteEncadree> =
    get("/orientation/mes-encadrements", ListSerializer(ActiviteEncadree.serializer()))

suspend fun ApiClient.participantsOrientation(activite: String): List<ParticipantOrientation> =
    get("/orientation/activites/${ApiClient.q(activite)}/participants", ListSerializer(ParticipantOrientation.serializer()))

suspend fun ApiClient.pointerOrientation(activite: String, eleve: String, presence: String, cle: String? = null) {
    envoyerSansReponse(
        "POST", "/orientation/activites/${ApiClient.seg(activite)}/presences/${ApiClient.seg(eleve)}",
        json.encodeToString(PointageOrientationBody.serializer(), PointageOrientationBody(presence)), cle,
    )
}

suspend fun ApiClient.modifierCarnetOrientation(id: String, corps: ModifEntreeCarnetBody, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/carnet/${ApiClient.seg(id)}/modification", json.encodeToString(ModifEntreeCarnetBody.serializer(), corps), cle)
}

suspend fun ApiClient.supprimerCarnetOrientation(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/carnet/${ApiClient.seg(id)}/suppression", "{}", cle)
}

suspend fun ApiClient.voeuxParcoursup(eleve: String): List<VoeuParcoursup> =
    get("/orientation/parcoursup/voeux?eleve_id=${ApiClient.q(eleve)}", ListSerializer(VoeuParcoursup.serializer()))

suspend fun ApiClient.declarerVoeuParcoursup(corps: NouveauVoeuParcoursupBody, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/parcoursup/voeux", json.encodeToString(NouveauVoeuParcoursupBody.serializer(), corps), cle)
}

suspend fun ApiClient.retirerVoeuParcoursup(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/parcoursup/voeux/${ApiClient.seg(id)}/retrait", "{}", cle)
}

/** Rien tant que la date nationale de consultation n'est pas atteinte (le serveur rend `null`). */
suspend fun ApiClient.ficheAvenir(eleve: String): FicheAvenir? =
    get("/orientation/parcoursup/fiche?eleve_id=${ApiClient.q(eleve)}", FicheAvenir.serializer().nullable)

suspend fun ApiClient.demandesCorrectionFiche(): List<DemandeCorrectionFiche> =
    get("/orientation/parcoursup/fiche/demandes", ListSerializer(DemandeCorrectionFiche.serializer()))

suspend fun ApiClient.demanderCorrectionFiche(texte: String, cle: String? = null) {
    envoyerSansReponse("POST", "/orientation/parcoursup/fiche/demandes", json.encodeToString(NouvelleDemandeCorrectionBody.serializer(), NouvelleDemandeCorrectionBody(texte)), cle)
}

suspend fun ApiClient.avisChefOrientation(eleve: String): List<AvisChef> =
    get("/orientation/parcoursup/avis?eleve_id=${ApiClient.q(eleve)}", ListSerializer(AvisChef.serializer()))

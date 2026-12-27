package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Inclusion : mesures en classe (socle 35, lot IN3b) ----------
// Sources : `ent-api/src/inclusion_in3b.rs`, `ent-db/src/inclusion_in3b.rs`. Application et non-application des mesures, signalements
// de la famille ou de l'élève. Le serveur juge tout (portée, droit, motif) : le client n'affiche que ce qui est renvoyé, 403 =
// « information non disponible ». Santé indirecte : jamais de cache hors ligne (préfixe `/inclusion/`), jamais dans les journaux.

@Serializable
data class VersionSansLecture(
    @SerialName("version_id") val versionId: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("en_vigueur_du") val enVigueurDu: String,
    val jours: Int = 0,
    @SerialName("a_relancer") val aRelancer: Boolean = false,
)

@Serializable
data class SyntheseApplication(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val code: String,
    val libelle: String,
    val appliquees: Long = 0,
    val impossibles: Long = 0,
)

@Serializable
data class SignalementVue(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val code: String,
    val libelle: String,
    val origine: String,
    @SerialName("signale_le") val signaleLe: String,
)

@Serializable
data class MonSignalement(
    val id: String,
    val code: String,
    val libelle: String,
    /** Prénom de l'enfant concerné (famille de plusieurs enfants). */
    val prenom: String = "",
    @SerialName("signale_le") val signaleLe: String,
    @SerialName("traite_le") val traiteLe: String? = null,
    val reponse: String? = null,
)

/** `POST /inclusion/mesures/application` : `statut` `appliquee` (sans motif) ou `impossible` (avec motif). */
@Serializable
data class NoterApplicationBody(
    @SerialName("eleve_id") val eleveId: String,
    val code: String,
    val statut: String,
    val motif: String? = null,
)

@Serializable
data class SignalerNonApplicationBody(@SerialName("eleve_id") val eleveId: String, val code: String)

@Serializable
data class TraiterSignalementBody(val reponse: String)

object InclusionMesures {
    val MODULE = Module("INCLUSION_MESURES", "Mesures en classe", 115, "inclusion")

    /** Personnel qui lit les aménagements (le serveur juge élève par élève), famille et élève (signalements). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE || (c.profil == Profil.PERSONNEL && c.a("amenagements.lire"))
    }

    const val STATUT_APPLIQUEE = "appliquee"
    const val STATUT_IMPOSSIBLE = "impossible"
    const val INDISPONIBLE = "Information non disponible."
    const val SIGNALE = "Votre signalement est transmis à l'équipe. Vous verrez sa réponse ici."
    const val TRAITE = "Réponse enregistrée."
    const val APPLICATION_NOTEE = "Application enregistrée."

    /** Motifs acceptés par le serveur quand une mesure n'a pas pu être appliquée, dans l'ordre d'affichage. */
    val MOTIFS = listOf("materiel", "temps", "absence_accompagnant", "autre")

    /** Réponses codées d'un signalement, dans l'ordre d'affichage. */
    val REPONSES = listOf("corrigee", "expliquee", "sans_suite")

    fun libelleMotif(m: String): String = when (m) {
        "materiel" -> "Matériel manquant"
        "temps" -> "Temps insuffisant"
        "absence_accompagnant" -> "Accompagnant absent"
        "autre" -> "Autre raison"
        else -> m
    }

    fun libelleReponse(r: String?): String = when (r) {
        "corrigee" -> "Corrigé : la mesure est de nouveau appliquée"
        "expliquee" -> "Expliqué : l'équipe a donné une explication"
        "sans_suite" -> "Sans suite"
        null -> "En attente de réponse"
        else -> r
    }

    fun libelleOrigine(o: String): String = when (o) {
        "famille" -> "Famille"
        "eleve" -> "Élève"
        else -> o
    }

    /** Corps d'une note d'application ; un motif n'accompagne que « impossible » (le serveur refuse le reste). */
    fun corpsApplication(eleveId: String, code: String, appliquee: Boolean, motif: String?) =
        if (appliquee) NoterApplicationBody(eleveId, code, STATUT_APPLIQUEE, null)
        else NoterApplicationBody(eleveId, code, STATUT_IMPOSSIBLE, motif)

    /** `null` : recevable. Le motif est obligatoire quand la mesure n'a pas pu être appliquée. */
    fun erreurApplication(appliquee: Boolean, motif: String?): String? =
        if (!appliquee && (motif == null || motif !in MOTIFS)) "Choisissez la raison." else null

    fun nomComplet(prenom: String, nom: String) = "$prenom $nom"

    fun tauxApplication(s: SyntheseApplication): String {
        val total = s.appliquees + s.impossibles
        return if (total == 0L) "Aucune note" else "${s.appliquees} sur $total appliquées"
    }

    fun intentionApplication(c: NoterApplicationBody) = "mesure-application:${c.eleveId}:${c.code}:${c.statut}:${c.motif.orEmpty()}"
    fun intentionSignalement(c: SignalerNonApplicationBody) = "mesure-signalement:${c.eleveId}:${c.code}"
    fun intentionReponse(id: String, reponse: String) = "mesure-reponse:$id:$reponse"
}

// ---------- Appels ----------

suspend fun ApiClient.mesuresNonLues(): List<VersionSansLecture> =
    get("/inclusion/mesures/non-lues", ListSerializer(VersionSansLecture.serializer()))

suspend fun ApiClient.noterApplication(corps: NoterApplicationBody, cle: String? = null) {
    postSansReponse("/inclusion/mesures/application", json.encodeToString(NoterApplicationBody.serializer(), corps), cle)
}

suspend fun ApiClient.syntheseApplication(): List<SyntheseApplication> =
    get("/inclusion/mesures/application/synthese", ListSerializer(SyntheseApplication.serializer()))

suspend fun ApiClient.signalementsMesures(): List<SignalementVue> =
    get("/inclusion/mesures/signalements", ListSerializer(SignalementVue.serializer()))

suspend fun ApiClient.signalerNonApplication(corps: SignalerNonApplicationBody, cle: String? = null): CreeBody =
    post("/inclusion/mesures/signalements", json.encodeToString(SignalerNonApplicationBody.serializer(), corps), CreeBody.serializer(), cle = cle)

suspend fun ApiClient.traiterSignalement(id: String, corps: TraiterSignalementBody, cle: String? = null) {
    postSansReponse("/inclusion/mesures/signalements/${ApiClient.seg(id)}/reponse", json.encodeToString(TraiterSignalementBody.serializer(), corps), cle)
}

suspend fun ApiClient.mesSignalementsMesures(): List<MonSignalement> =
    get("/inclusion/mesures/mes-signalements", ListSerializer(MonSignalement.serializer()))

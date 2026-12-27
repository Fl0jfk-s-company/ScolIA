package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Alerte d'urgence » (socle 8, lot N10 ; NTF-85, 87, 90, 139) : la direction déclenche en deux gestes (aperçu, confirmation), lance
// un exercice, publie un point de situation, lève l'alerte ou corrige un envoi par erreur, et suit les accusés de réception. Chacun,
// quel que soit son rôle, voit les alertes qu'il a reçues et confirme « J'ai pris connaissance ». Sources : `ent-api/src/ntf_routes.rs`
// et `ent-db/src/ntf/urgence_db.rs`. Le serveur décide de tout (droit `notifications.urgence.declencher`, audience, protections, texte
// figé à l'aperçu). Tant qu'aucun fournisseur n'est branché, la remise est **simulée** : l'écran le dit, aucun push, SMS ni e-mail ne part.
// Jamais gardé hors ligne.

@Serializable
data class ModeleUrgence(
    val code: String,
    val titre: String,
    val texte: String,
    val personnalise: Boolean = false,
    val actif: Boolean = true,
    @SerialName("revu_le") val revuLe: String? = null,
    @SerialName("revision_due") val revisionDue: Boolean = false,
    /** Se déclenche seul (sinon : suite d'une alerte en cours). */
    val declenchable: Boolean = false,
)

@Serializable
data class AudienceUrgence(
    val personnels: Long = 0,
    val familles: Long = 0,
    /** Exclus par une mesure de protection : la direction décide d'un contact individuel. */
    val exclus: Long = 0,
    @SerialName("non_joignables") val nonJoignables: Long = 0,
)

@Serializable
data class ApercuUrgence(
    @SerialName("preparation_id") val preparationId: String,
    val modele: String,
    val texte: String,
    val exercice: Boolean = false,
    val audience: AudienceUrgence = AudienceUrgence(),
    @SerialName("remise_simulee") val remiseSimulee: Boolean = true,
    @SerialName("expire_le") val expireLe: String? = null,
)

@Serializable
data class AlerteUrgence(
    val id: String,
    val modele: String,
    val exercice: Boolean = false,
    val texte: String,
    /** `en_cours`, `levee` ou `annulee`. */
    val statut: String = "en_cours",
    @SerialName("suite_de") val suiteDe: String? = null,
    @SerialName("declenche_le") val declencheLe: String? = null,
    @SerialName("clos_le") val closLe: String? = null,
    val audience: AudienceUrgence = AudienceUrgence(),
    @SerialName("remise_simulee") val remiseSimulee: Boolean = true,
)

@Serializable
data class TauxUrgence(val total: Long = 0, val accuses: Long = 0)

@Serializable
data class SansAccuseUrgence(@SerialName("compte_id") val compteId: String, val nom: String? = null)

@Serializable
data class SuiviUrgence(
    val urgence: AlerteUrgence,
    val personnels: TauxUrgence = TauxUrgence(),
    val familles: TauxUrgence = TauxUrgence(),
    @SerialName("sans_accuse") val sansAccuse: List<SansAccuseUrgence> = emptyList(),
    @SerialName("non_joignables") val nonJoignables: Long = 0,
    val exclus: Long = 0,
    val suites: List<AlerteUrgence> = emptyList(),
)

/** `GET /notifications/urgence/mes-alertes` : une alerte que **j'ai reçue**. */
@Serializable
data class AlerteRecue(
    @SerialName("urgence_id") val urgenceId: String,
    val modele: String,
    val exercice: Boolean = false,
    val texte: String,
    val statut: String = "en_cours",
    @SerialName("declenche_le") val declencheLe: String? = null,
    @SerialName("accuse_le") val accuseLe: String? = null,
)

@Serializable
internal data class DemandeUrgenceCorps(
    val modele: String,
    val exercice: Boolean = false,
    @SerialName("avec_familles") val avecFamilles: Boolean = false,
    val phrase: String? = null,
    @SerialName("suite_de") val suiteDe: String? = null,
)

@Serializable
internal data class DeclencherCorps(@SerialName("preparation_id") val preparationId: String)

/** « C'est bien moi », après l'envoi d'une alerte : la preuve ne s'affiche jamais. */
@Serializable
internal data class ConfirmationAlerteCorps(val confirmation: String) {
    override fun toString() = "ConfirmationAlerteCorps"
}

object CheminsUrgence {
    const val ALERTES = "/notifications/urgence"
    const val MODELES = "/notifications/urgence/modeles"
    const val PREPARER = "/notifications/urgence/preparer"
    const val DECLENCHER = "/notifications/urgence/declencher"
    const val MES_ALERTES = "/notifications/urgence/mes-alertes"
    fun suivi(id: String) = "/notifications/urgence/${ApiClient.seg(id)}/suivi"
    fun accuser(id: String) = "/notifications/urgence/${ApiClient.seg(id)}/accuser"
    fun confirmer(id: String) = "/notifications/urgence/${ApiClient.seg(id)}/confirmer"
}

/** Les modèles validés à froid de l'établissement. */
suspend fun ApiClient.urgenceModeles(): List<ModeleUrgence> =
    get(CheminsUrgence.MODELES, ListSerializer(ModeleUrgence.serializer()))

/** Alertes en cours puis récentes (tableau de la direction). */
suspend fun ApiClient.urgenceAlertes(): List<AlerteUrgence> =
    get(CheminsUrgence.ALERTES, ListSerializer(AlerteUrgence.serializer()))

/** Premier geste : l'aperçu (texte exact, audience comptée). Rien n'est envoyé. */
suspend fun ApiClient.urgencePreparer(
    modele: String,
    exercice: Boolean,
    avecFamilles: Boolean = false,
    phrase: String? = null,
    suiteDe: String? = null,
): ApercuUrgence = post(
    CheminsUrgence.PREPARER,
    json.encodeToString(
        DemandeUrgenceCorps.serializer(),
        DemandeUrgenceCorps(modele, exercice, avecFamilles, phrase?.trim()?.ifEmpty { null }, suiteDe),
    ),
    ApercuUrgence.serializer(),
)

/** Deuxième geste : confirme l'aperçu (usage unique, trois minutes). `cle` : clé d'idempotence de l'intention. */
suspend fun ApiClient.urgenceDeclencher(preparationId: String, cle: String? = null): AlerteUrgence =
    post(CheminsUrgence.DECLENCHER, json.encodeToString(DeclencherCorps.serializer(), DeclencherCorps(preparationId)), AlerteUrgence.serializer(), cle = cle)

/** Facultatif, après l'envoi : l'auteur confirme que c'est bien lui. L'alerte est déjà partie quoi qu'il arrive. */
suspend fun ApiClient.urgenceConfirmer(id: String, preuve: String) {
    postSansReponse(CheminsUrgence.confirmer(id), json.encodeToString(ConfirmationAlerteCorps.serializer(), ConfirmationAlerteCorps(preuve)))
}

suspend fun ApiClient.urgenceSuivi(id: String): SuiviUrgence =
    get(CheminsUrgence.suivi(id), SuiviUrgence.serializer())

/** Les alertes que j'ai reçues (en cours, ou des dernières 24 heures). */
suspend fun ApiClient.mesAlertesUrgence(): List<AlerteRecue> =
    get(CheminsUrgence.MES_ALERTES, ListSerializer(AlerteRecue.serializer()))

/** « J'ai pris connaissance » : geste explicite, rejouable sans effet. 404 : alerte qui n'est pas à moi. */
suspend fun ApiClient.accuserAlerteUrgence(id: String, cle: String? = null) {
    postSansReponse(CheminsUrgence.accuser(id), "{}", cle)
}

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object Urgence {
    val MODULE = Module("URGENCE", "Alerte d'urgence", 286, "alerte")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("notifications.urgence.declencher") }

    const val SIMULEE =
        "Remise simulée : aucun fournisseur n'est encore branché. Aucune notification, aucun SMS et aucun e-mail ne part ; l'alerte, le suivi et les accusés fonctionnent pour de bon."
    const val CONFIRMER_TITRE = "Confirmer que c'est bien vous"
    const val CONFIRMER_FACULTATIF = "Facultatif : l'alerte est déjà partie."
    const val CONFIRMER_PASSKEY = "Confirmer avec ma passkey"
    const val PLUS_TARD = "Plus tard"
    const val CONFIRMEE = "Confirmé : c'est bien vous."
    const val NON_CONFIRMEE = "Non confirmé : l'alerte est bien partie."
    const val AUCUNE_ALERTE = "Aucune alerte en cours."
    const val AUCUNE_RECUE = "Aucune alerte reçue."
    const val APERCU_EXPLICATION = "Voici exactement ce qui sera envoyé. Rien ne part tant que vous ne confirmez pas."
    const val VRAIE_ALERTE = "VRAIE ALERTE"
    const val VRAIE_ALERTE_EXPLICATION = "Ce n'est pas un exercice : les personnes jointes agiront."
    const val PHRASE_MAX = 200
    const val EXERCICE_FAMILLES = "Joindre aussi les familles pendant l'exercice"

    const val MODELE_POINT = "point_de_situation"
    const val MODELE_FIN = "fin_alerte"
    const val MODELE_ERREUR = "envoye_par_erreur"

    fun libelleStatut(code: String, exercice: Boolean = false): String = when (code) {
        "en_cours" -> if (exercice) "Exercice en cours" else "En cours"
        "levee" -> if (exercice) "Exercice terminé" else "Alerte levée"
        "annulee" -> "Envoyée par erreur"
        else -> "État inconnu"
    }

    /** Modèles qui se déclenchent seuls, ceux de l'établissement désactivés écartés. */
    fun declenchables(l: List<ModeleUrgence>): List<ModeleUrgence> = l.filter { it.declenchable && it.actif }

    fun modelesARevoir(l: List<ModeleUrgence>): Int = l.count { it.revisionDue }

    fun phraseValide(p: String): Boolean = p.trim().length <= PHRASE_MAX

    /** Un point de situation dit ce qui a changé : la phrase est obligatoire (le serveur refuse sans phrase). */
    fun phraseRequise(modele: String): Boolean = modele == MODELE_POINT

    /** « 12 personnels, 480 familles ; 3 exclues par une mesure de protection ; 5 sans moyen de les joindre. » */
    fun resumeAudience(a: AudienceUrgence): String {
        val parties = mutableListOf<String>()
        parties += pluriel(a.personnels, "personnel", "personnels")
        if (a.familles > 0) parties += pluriel(a.familles, "famille", "familles")
        var s = parties.joinToString(", ")
        if (a.exclus > 0) s += " ; " + pluriel(a.exclus, "personne exclue", "personnes exclues") + " par une mesure de protection (contact individuel à décider)"
        if (a.nonJoignables > 0) s += " ; " + pluriel(a.nonJoignables, "personne sans moyen de la joindre", "personnes sans moyen de les joindre")
        return "$s."
    }

    private fun pluriel(n: Long, un: String, plusieurs: String) = "$n ${if (n <= 1) un else plusieurs}"

    /** « 12 sur 18 (67 %) » ; rien à joindre : « Aucun ». */
    fun taux(t: TauxUrgence): String =
        if (t.total <= 0) "Aucun" else "${t.accuses} sur ${t.total} (${t.accuses * 100 / t.total} %)"

    /** Alertes à confirmer en premier, puis la plus récente. */
    fun trierRecues(l: List<AlerteRecue>): List<AlerteRecue> =
        l.sortedWith(compareByDescending<AlerteRecue> { it.accuseLe == null && it.statut == "en_cours" }.thenByDescending { it.declencheLe ?: "" })

    /** Relecture de l'accueil tant qu'il est ouvert. */
    const val RELECTURE_ACCUEIL_MS = 60_000L

    /** Alertes en cours seulement (pas les exercices terminés ni les alertes levées) : ce que l'accueil affiche tout de suite. */
    fun enCours(l: List<AlerteRecue>): List<AlerteRecue> = trierRecues(l.filter { it.statut == "en_cours" })

    fun aConfirmer(l: List<AlerteRecue>): Int = l.count { it.accuseLe == null && it.statut == "en_cours" }

    /** En exercice, le texte porte déjà « EXERCICE » (posé par le serveur) ; le badge le répète sans rien changer. */
    fun badge(exercice: Boolean): String? = if (exercice) "EXERCICE" else null

    /** Avant l'envoi, les deux cas sont nommés : un exercice, ou une vraie alerte (case « exercice » oubliée). */
    fun badgeEnvoi(exercice: Boolean): String = badge(exercice) ?: VRAIE_ALERTE

    fun boutonConfirmer(exercice: Boolean): String = if (exercice) "Lancer l'exercice" else "Envoyer une vraie alerte"

    /** Ce qui vient de se passer : jamais « envoyée » quand rien n'est parti. */
    fun messageApresEnvoi(a: AlerteUrgence): String {
        val fait = when {
            a.suiteDe != null -> "Le message est enregistré."
            a.exercice -> "L'exercice est lancé."
            else -> "L'alerte est déclenchée."
        }
        return if (a.remiseSimulee) "$fait Remise simulée : aucune notification, aucun SMS, aucun e-mail n'est parti. Prévenez les personnes par un autre moyen." else fait
    }

    /** Une suite se nomme par ce qu'elle est : son état est celui de l'alerte d'origine. */
    fun titreSuite(modele: String): String = when (modele) {
        MODELE_POINT -> "Point de situation"
        MODELE_FIN -> "Fin d'alerte"
        MODELE_ERREUR -> "Envoyée par erreur"
        else -> "Message"
    }

    /** Alertes d'origine en cours seulement : on ne publie une suite que sur une alerte en cours. */
    fun suivables(l: List<AlerteUrgence>): List<AlerteUrgence> = l.filter { it.suiteDe == null }

    fun intentionDeclencher(preparationId: String) = "urgence-declencher:$preparationId"
    fun intentionAccuser(id: String) = "urgence-accuser:$id"
}

package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable

// ---------- Santé (socle 34, lots S2a, S3a, S3b ; mobile S11 : infirmerie et PAI) ----------
// Sources : `ent-db/src/sante_s2.rs` (`FileInfirmerie`, `MouvementVue`, `Arrivee`, `Issue`) et `sante_s3.rs` (`PaiVue`,
// `LigneRegistre`). Le serveur décide de tout. Ces données sont de la santé : **jamais en cache hors ligne**, jamais dans
// les journaux, aucune copie locale d'un document du cabinet (`34_SANTE.md` §21, corrige SD-24). Le registre ne porte
// ni motif ni soin (N-1) : le mobile n'en affiche ni n'en saisit.

@Serializable
data class FermetureInfirmerie(
    val id: String,
    val debut: String,
    @SerialName("fin_prevue") val finPrevue: String? = null,
    val motif: String = "",
)

/** `GET /sante/infirmerie/etat` (et dans la file) : ouverte ou fermée, sans donnée de santé. */
@Serializable
data class EtatInfirmerie(
    val ouverte: Boolean,
    /** `fermeture` ou `sans_soignant`. */
    val cause: String? = null,
    val fermeture: FermetureInfirmerie? = null,
    val consigne: String? = null,
)

/** Un mouvement à l'infirmerie : aucun motif, aucun soin. */
@Serializable
data class MouvementInfirmerie(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val classe: String? = null,
    val origine: String = "",
    val urgent: Boolean = false,
    @SerialName("envoye_le") val envoyeLe: String? = null,
    @SerialName("arrivee_le") val arriveeLe: String? = null,
    @SerialName("repos_jusqua") val reposJusqua: String? = null,
    val issue: String? = null,
    val confidentiel: Boolean = false,
    @SerialName("a_valider") val aValider: Boolean = false,
    val annule: Boolean = false,
)

/** `GET /sante/mouvements/file`. */
@Serializable
data class FileInfirmerie(
    val infirmerie: EtatInfirmerie,
    @SerialName("en_route") val enRoute: List<MouvementInfirmerie> = emptyList(),
    val presents: List<MouvementInfirmerie> = emptyList(),
    @SerialName("a_valider") val aValider: List<MouvementInfirmerie> = emptyList(),
)

/** `POST /sante/mouvements/arrivees`. L'heure et le contexte sont ceux du serveur par défaut (« maintenant », « journee »). */
@Serializable
data class ArriveeBody(
    @SerialName("eleve_id") val eleveId: String,
    val confidentiel: Boolean = false,
)

/** `POST /sante/mouvements/{id}/issue`. Les issues « domicile », « transport » et « internat » passent par la remise (web). */
@Serializable
data class IssueBody(
    val issue: String,
    @SerialName("secours_numero") val secoursNumero: String? = null,
)

/** Mouvement tel que le serveur le rend après une écriture (champs utiles seulement). */
@Serializable
data class MouvementRendu(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val issue: String? = null,
)

@Serializable
data class SignatureDuPai(val partie: String, val mode: String = "", @SerialName("signe_le") val signeLe: String = "", val moi: Boolean = false)

@Serializable
data class VersionDuPai(
    val version: Int,
    /** `a_signer`, `en_vigueur`, `remplacee`, `abandonnee`. */
    val statut: String,
    @SerialName("ordonnance_requise") val ordonnanceRequise: Boolean = false,
    @SerialName("cree_le") val creeLe: String = "",
    val signatures: List<SignatureDuPai> = emptyList(),
    val manquantes: List<String> = emptyList(),
    /** Ce que la signature engage (catalogue, jamais de contenu médical) ; l'empreinte est celle que le serveur compare. */
    val sorties: String = "",
    val empreinte: String = "",
    val consignes: List<ConsigneDuPai> = emptyList(),
)

@Serializable
data class ConsigneDuPai(val code: String = "", val libelle: String = "")

/** `GET /sante/eleves/{id}/pai-v2` : `null` quand l'élève n'a pas de PAI. Aucun contenu médical en N-1. */
@Serializable
data class PaiDeLEleve(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
    @SerialName("version_en_vigueur") val versionEnVigueur: Int? = null,
    val du: String? = null,
    val au: String? = null,
    val echeance: String? = null,
    /** `cercle`, `organisation`, `titulaire` ou `eleve`. */
    val lecture: String = "",
    @SerialName("soins_suspendus") val soinsSuspendus: Boolean = false,
    val versions: List<VersionDuPai> = emptyList(),
)

/** `GET /sante/pai-v2/registre` (cercle de soins). */
@Serializable
data class LignePai(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    val etat: String,
    @SerialName("version_a_signer") val versionASigner: Int? = null,
    val echeance: String? = null,
    @SerialName("ordonnance_requise") val ordonnanceRequise: Boolean = false,
    @SerialName("a_regulariser") val aRegulariser: Boolean = false,
    @SerialName("soins_suspendus") val soinsSuspendus: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Sante {
    /** File de l'infirmerie et registre des PAI : qui saisit le registre (infirmière du cercle de soins) ; le serveur juge. */
    val MODULE_INFIRMERIE = Module("INFIRMERIE", "Infirmerie", 188, "personne")

    /** Le PAI de l'élève, ou de l'enfant pour une famille (lecture). */
    val MODULE_PAI = Module("MON_PAI", "PAI", 189, "valide")

    val DECLARATION_INFIRMERIE: DeclarationModule = declarer(MODULE_INFIRMERIE, 3) { c -> c.profil == Profil.PERSONNEL && c.a("sante.registre.saisir") }

    val DECLARATION_PAI: DeclarationModule = declarer(MODULE_PAI) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** Chemins de santé : aucune lecture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/sante/"

    /** Issues que le mobile propose : la remise à la famille, à l'internat ou au transport passe par la fiche « famille et remise ». */
    val ISSUES = listOf("retour_classe", "secours", "parti_sans_autorisation", "non_arrive")

    /** Numéros d'appel des secours que le serveur accepte. */
    val NUMEROS_SECOURS = listOf("15", "18", "112", "114")

    fun libelleIssue(i: String): String = when (i) {
        "retour_classe" -> "Retour en classe"
        "secours" -> "Pris en charge par les secours"
        "parti_sans_autorisation" -> "Parti sans autorisation"
        "non_arrive" -> "Jamais arrivé"
        "domicile", "transport_famille", "internat" -> "Remis"
        else -> i
    }

    /** Issues dont une confirmation explicite est exigée : elles déclenchent une recherche ou les secours. */
    fun issueGrave(i: String): Boolean = i == "secours" || i == "parti_sans_autorisation" || i == "non_arrive"

    /** `secours` exige le numéro appelé ; les autres issues n'en portent pas. `null` : recevable. */
    fun erreurIssue(issue: String, numero: String?): String? = when {
        issue !in ISSUES -> "Issue inconnue."
        issue == "secours" && numero !in NUMEROS_SECOURS -> "Indiquez le numéro appelé (15, 18, 112 ou 114)."
        issue != "secours" && numero != null -> "Le numéro n'est demandé que pour les secours."
        else -> null
    }

    fun corpsIssue(issue: String, numero: String?) = IssueBody(issue, if (issue == "secours") numero else null)

    /** Intention d'écriture : une même issue pour un même mouvement (un rejeu de clé est refusé, 409). */
    fun intentionIssue(mouvementId: String, corps: IssueBody): String = "sante-issue:$mouvementId\u001F${corps.issue}\u001F${corps.secoursNumero.orEmpty()}"

    fun intentionArrivee(corps: ArriveeBody): String = "sante-arrivee:${corps.eleveId}\u001F${corps.confidentiel}"

    /** Libellé d'une cause de fermeture ou de l'absence de soignant. */
    fun libelleCause(cause: String?): String = when (cause) {
        "fermeture" -> "Infirmerie fermée"
        "sans_soignant" -> "Aucun soignant en fonction"
        null -> ""
        else -> "Infirmerie indisponible"
    }

    fun libelleEtatPai(etat: String): String = when (etat) {
        "en_vigueur" -> "En vigueur"
        "a_signer" -> "À signer"
        "brouillon" -> "En préparation"
        "retire" -> "Retiré"
        "expire" -> "Expiré"
        else -> etat
    }

    fun libelleStatutVersion(statut: String): String = when (statut) {
        "a_signer" -> "À signer"
        "en_vigueur" -> "En vigueur"
        "remplacee" -> "Remplacée"
        "abandonnee" -> "Abandonnée"
        else -> statut
    }

    fun libellePartie(p: String): String = when (p) {
        "medecin" -> "Médecin"
        "titulaire" -> "Responsable légal"
        "chef" -> "Chef d'établissement"
        "infirmier" -> "Infirmière"
        "eleve" -> "Élève"
        else -> p
    }

    /** Signatures encore attendues, en libellés ; vide quand rien ne manque. */
    fun manquantes(v: VersionDuPai): List<String> = v.manquantes.map(::libellePartie)

    /** Version à lire d'abord : celle à signer, sinon celle en vigueur, sinon la plus récente. */
    fun versionAffichee(p: PaiDeLEleve): VersionDuPai? =
        p.versions.firstOrNull { it.statut == "a_signer" } ?: p.versions.firstOrNull { it.statut == "en_vigueur" } ?: p.versions.maxByOrNull { it.version }

    /** Lignes du registre qui demandent une action, d'abord. */
    fun aTraiter(l: LignePai): Boolean = l.versionASigner != null || l.aRegulariser || l.soinsSuspendus
}

// ---------- Appels ----------

suspend fun ApiClient.etatInfirmerie(): EtatInfirmerie = get("/sante/infirmerie/etat", EtatInfirmerie.serializer())

suspend fun ApiClient.fileInfirmerie(): FileInfirmerie = get("/sante/mouvements/file", FileInfirmerie.serializer())

suspend fun ApiClient.enregistrerArrivee(corps: ArriveeBody, cle: String? = null): MouvementRendu =
    post("/sante/mouvements/arrivees", json.encodeToString(ArriveeBody.serializer(), corps), MouvementRendu.serializer(), cle = cle)

suspend fun ApiClient.poserIssue(mouvementId: String, corps: IssueBody, cle: String? = null): MouvementRendu =
    post(
        "/sante/mouvements/${ApiClient.seg(mouvementId)}/issue",
        json.encodeToString(IssueBody.serializer(), corps),
        MouvementRendu.serializer(),
        cle = cle,
    )

suspend fun ApiClient.registrePai(): List<LignePai> = get("/sante/pai-v2/registre", ListSerializer(LignePai.serializer()))

/** `null` : pas de PAI (le serveur répond `null`). */
suspend fun ApiClient.paiDeLEleve(eleveId: String): PaiDeLEleve? =
    get("/sante/eleves/${ApiClient.seg(eleveId)}/pai-v2", PaiDeLEleve.serializer().nullable)

/** Ce que l'établissement dit de son infirmerie (SAN-105). L'astreinte n'est rendue qu'au personnel. */
@Serializable
data class DeclarationInfirmerie(
    val lieu: String? = null,
    val horaires: String? = null,
    val telephone: String? = null,
    val astreinte: String? = null,
) {
    /** Les lignes à afficher ; vide tant que l'établissement n'a rien saisi. */
    val lignes: List<String>
        get() = listOfNotNull(
            lieu?.let { "Où : $it" },
            horaires?.let { "Horaires : $it" },
            telephone?.let { "Téléphone : $it" },
            astreinte?.let { "En dehors des horaires : $it" },
        )
}

suspend fun ApiClient.declarationInfirmerie(): DeclarationInfirmerie =
    get("/sante/infirmerie/declaration", DeclarationInfirmerie.serializer())

package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Accueil et sûreté (socle 14, lot AC2) : remise d'un élève à une personne ----------
// Sources : `ent-types/src/accueil.rs` (`PersonnesAutoriseesDto`, `PersonneRemiseDto`, `RemiseSaisieDto`, `RemiseDto`),
// `ent-db/src/accueil_ac2.rs` (R-AC9 à R-AC13). Le serveur décide de tout (droit `accueil.remise`, vérification du socle 4 :
// titulaire, personne autorisée, tiers ; une interdiction l'emporte ; pièce d'identité vue ; remise refusée tracée sans jamais
// dire pourquoi). L'appli ne propose de remettre l'élève qu'à une personne que le serveur rend « autorisée » aujourd'hui, et
// n'affiche jamais le motif d'une interdiction (le serveur ne le rend pas). Noms d'élèves et d'adultes : lecture directe, jamais
// gardés sur l'appareil. La relecture des remises (droit `accueil.registre`) reste sur le web.

@Serializable
data class PersonneRemise(
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val prenom: String,
    /** Relation avec l'élève ; absente pour une personne interdite. */
    val relation: String? = null,
)

/** `GET /accueil/eleves/{id}/personnes-autorisees` : qui peut prendre l'élève aujourd'hui. Interdictions sans motif ni fondement. */
@Serializable
data class PersonnesPourRemise(
    @SerialName("eleve_id") val eleveId: String,
    val jour: String,
    val autorisees: List<PersonneRemise> = emptyList(),
    val interdites: List<PersonneRemise> = emptyList(),
    /** Une interdiction sans personne identifiée est en vigueur : on ne peut pas vérifier qui est à la porte, aucune remise. */
    @SerialName("interdiction_sans_cible") val interdictionSansCible: Boolean = false,
)

@Serializable
data class RemiseEleveBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("personne_id") val personneId: String,
    val motif: String,
    @SerialName("piece_verifiee") val pieceVerifiee: Boolean,
)

@Serializable
data class RemiseEleveFaite(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("personne_id") val personneId: String,
    /** `remis` ou `refuse` (un refus revient en erreur 403 : cette valeur ne s'affiche que si le serveur la rend). */
    val issue: String,
    val verdict: String,
    val relation: String? = null,
    val motif: String,
    val a: String,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object RemiseEleve {
    val MODULE = Module("REMISE_ELEVE", "Remise d'un élève", 123, "personne")

    const val ACTION = "accueil.remise"

    /** Remettre un élève : `accueil.remise`, portée établissement. */
    val DECLARATION: DeclarationModule = declarer(MODULE, 13) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement(ACTION) }

    val MOTIFS = listOf("fin_de_journee", "sortie_anticipee", "rendez_vous", "maladie_famille", "autre")

    const val MESSAGE_COUPURE = "La connexion a échoué : la remise n'est peut-être pas enregistrée. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois) ou relisez l'élève avant de décider."
    const val MESSAGE_PIECE = "Vérifiez la pièce d'identité de la personne avant la remise : ne notez jamais son numéro, indiquez seulement qu'elle a été vue."
    const val MESSAGE_SANS_CIBLE = "Une interdiction est en vigueur sans personne identifiée : ne remettez pas l'élève et prévenez la direction."
    const val MESSAGE_AUCUNE = "Aucune personne n'est autorisée à prendre cet élève aujourd'hui : ne le remettez pas et prévenez la direction."

    fun libelleMotif(m: String) = when (m) {
        "fin_de_journee" -> "Fin de journée"
        "sortie_anticipee" -> "Sortie anticipée"
        "rendez_vous" -> "Rendez-vous"
        "maladie_famille" -> "Maladie dans la famille"
        "autre" -> "Autre"
        else -> m
    }

    fun nomComplet(p: PersonneRemise) = "${p.prenom} ${p.nom}"

    fun detailPersonne(p: PersonneRemise) = p.relation.orEmpty()

    /** Peut-on proposer une remise ? Jamais si une interdiction sans cible est en vigueur, ni sans personne autorisée. */
    fun remisePossible(p: PersonnesPourRemise): Boolean = !p.interdictionSansCible && p.autorisees.isNotEmpty()

    /** Message à afficher quand aucune remise n'est proposée ; `null` sinon. */
    fun messageBlocage(p: PersonnesPourRemise): String? = when {
        p.interdictionSansCible -> MESSAGE_SANS_CIBLE
        p.autorisees.isEmpty() -> MESSAGE_AUCUNE
        else -> null
    }

    /** Un motif de la liste fermée et la pièce d'identité vue ; sinon `null`. Le serveur revérifie tout. */
    fun corps(eleveId: String, personneId: String?, motif: String, pieceVue: Boolean): RemiseEleveBody? =
        if (personneId == null || motif !in MOTIFS || !pieceVue) null else RemiseEleveBody(eleveId, personneId, motif, true)

    fun intention(b: RemiseEleveBody): String = "remise:${b.eleveId}:${b.personneId}:${b.motif}"

    fun questionRemise(eleve: String, personne: PersonneRemise, motif: String): String =
        "Remettre $eleve à ${nomComplet(personne)} ? (${libelleMotif(motif).lowercase()})"

    /** Texte après une remise enregistrée. Une sortie anticipée prévient l'appel du jour et les responsables (serveur). */
    fun infoRemise(eleve: String, personne: PersonneRemise, motif: String): String =
        "$eleve remis à ${nomComplet(personne)}." + if (motif != "fin_de_journee") " La sortie anticipée est connue de l'appel du jour et les responsables sont prévenus." else ""
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.personnesPourRemise(eleveId: String): PersonnesPourRemise =
    get("/accueil/eleves/${ApiClient.seg(eleveId)}/personnes-autorisees", PersonnesPourRemise.serializer())

/** 201. Un refus du serveur (personne interdite ou non autorisée) revient en erreur 403 avec un message sans motif. */
suspend fun ApiClient.remettreEleve(corps: RemiseEleveBody, cle: String? = null): RemiseEleveFaite =
    post("/accueil/remises", json.encodeToString(RemiseEleveBody.serializer(), corps), RemiseEleveFaite.serializer(), cle = cle)

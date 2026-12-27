package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Livret scolaire du lycée (socle 23, lot B11) ----------
// Sources : `ent-api/src/lsl.rs`, `ent-types/src/lsl.rs`, `ent-db/src/lsl.rs`. Version « quotidienne » : le professeur rédige l'appréciation
// annuelle de ses cours (brouillon ou validée), l'élève et sa famille (élève mineur) lisent le livret et demandent une explication sur l'avis
// une fois visé. Le serveur juge tout (droit, portée, livret visé donc figé, une demande en attente à la fois) : le client n'affiche que ce
// qui est renvoyé. Le tableur d'aide à la saisie, les engagements, le visa et la réponse aux explications restent sur le web.
// Données d'élèves : jamais de cache hors ligne (le serveur répond `no-store`), jamais dans les journaux.

@Serializable
data class LslLivretAppreciation(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String,
    val texte: String? = null,
    /** `brouillon` ou `validee` ; absent tant que rien n'est saisi. */
    val etat: String? = null,
    /** 0 tant que rien n'est saisi ; à renvoyer à l'enregistrement (le serveur refuse une version périmée). */
    val version: Int = 0,
)

@Serializable
data class LslLivretCours(
    @SerialName("cours_id") val coursId: String,
    val libelle: String,
    val eleves: List<LslLivretAppreciation> = emptyList(),
)

/** `POST /lsl/appreciations` : aucun champ à valeur par défaut (tous sont envoyés). */
@Serializable
data class LslLivretSaisieBody(
    @SerialName("cours_id") val coursId: String,
    @SerialName("eleve_id") val eleveId: String,
    val texte: String,
    val valider: Boolean,
    val version: Int,
)

@Serializable
data class LslLivretDemande(
    val id: String,
    val message: String,
    @SerialName("demandee_le") val demandeeLe: String,
    val reponse: String? = null,
)

@Serializable
data class LslLivretMoi(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    /** Code de l'avis ; absent tant que l'avis n'est pas visé. */
    val avis: String? = null,
    @SerialName("vise_le") val viseLe: String? = null,
    val engagements: List<String> = emptyList(),
    val demandes: List<LslLivretDemande> = emptyList(),
)

/** `POST /lsl/eleves/{id}/explications` : le message de la famille ou de l'élève (3 à 800 caractères). */
@Serializable
data class LslLivretTexteBody(val texte: String)

object LslLivret {
    val MODULE = Module("LSL_LIVRET", "Livret du lycée", 99, "valide")

    /**
     * Professeur qui rédige les appréciations annuelles (droit `lsl.saisir`) ; élève et famille (le serveur ne rend un livret que pour
     * un élève de première ou de terminale, et pour la famille tant que l'élève est mineur). Sans ce droit ni ce profil : rien.
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE || (c.profil == Profil.PERSONNEL && c.a("lsl.saisir"))
    }

    const val TEXTE_MAX = 600
    const val MESSAGE_MIN = 3
    const val MESSAGE_MAX = 800
    const val INDISPONIBLE = "Information non disponible."
    const val AUCUN_LIVRET = "Aucun livret à afficher. Le livret scolaire du lycée ne concerne que la première et la terminale."
    const val APPRECIATION_ENREGISTREE = "Appréciation enregistrée."
    const val APPRECIATION_VALIDEE = "Appréciation validée."
    const val DEMANDE_ENVOYEE = "Votre demande est transmise à l'établissement. Vous verrez la réponse ici."

    /** Libellés fixés par l'arrêté (`libelle_avis` côté serveur) ; un code inconnu est affiché tel quel. */
    fun libelleAvis(code: String): String = when (code) {
        "tres_favorable" -> "Très favorable"
        "favorable" -> "Favorable"
        "doit_faire_ses_preuves" -> "Doit faire ses preuves"
        else -> code
    }

    fun libelleEtat(etat: String?): String = when (etat) {
        "brouillon" -> "Brouillon"
        "validee" -> "Validée"
        null -> "Pas encore rédigée"
        else -> etat
    }

    fun nomComplet(prenom: String, nom: String) = "$prenom $nom"

    /** Classe et état de l'appréciation (le numéro de version reste technique). */
    fun resume(e: LslLivretAppreciation) = "${e.classe} — ${libelleEtat(e.etat)}"

    /** Nombre d'appréciations restant à valider dans le cours (aucune, ou en brouillon). */
    fun restantes(c: LslLivretCours): Int = c.eleves.count { it.etat != "validee" }

    /** Longueur comptée comme le serveur : texte rogné, en caractères (pas en unités UTF-16). */
    fun longueur(texte: String): Int = texte.trim().let { it.codePointCount(0, it.length) }

    /** Après une erreur de transport l'issue est incertaine : on invite à vérifier avant de recommencer. */
    const val MESSAGE_COUPURE = "La connexion a échoué : l'envoi n'est peut-être pas parti. Rouvrez l'écran pour le vérifier avant de recommencer."

    /** `null` : recevable. Le serveur compte les caractères du texte rogné (1 à 600). */
    fun erreurAppreciation(texte: String): String? {
        val n = longueur(texte)
        return when {
            n == 0 -> "Rédigez l'appréciation."
            n > TEXTE_MAX -> "L'appréciation ne doit pas dépasser $TEXTE_MAX caractères."
            else -> null
        }
    }

    /** `null` : recevable (3 à 800 caractères, comme le serveur). */
    fun erreurMessage(texte: String): String? {
        val n = longueur(texte)
        return when {
            n < MESSAGE_MIN -> "Écrivez votre question (au moins $MESSAGE_MIN caractères)."
            n > MESSAGE_MAX -> "Le message ne doit pas dépasser $MESSAGE_MAX caractères."
            else -> null
        }
    }

    /** La version est celle lue : le serveur refuse l'enregistrement si l'appréciation a changé entre-temps. */
    fun corpsAppreciation(coursId: String, e: LslLivretAppreciation, texte: String, valider: Boolean) =
        LslLivretSaisieBody(coursId, e.eleveId, texte.trim(), valider, e.version)

    fun corpsMessage(texte: String) = LslLivretTexteBody(texte.trim())

    /**
     * Pistes d'affichage seulement (le serveur reste juge, 409 sinon) : une demande se fait quand l'avis est visé et qu'aucune
     * demande précédente n'attend sa réponse.
     */
    fun peutDemander(m: LslLivretMoi): Boolean = m.avis != null && m.demandes.none { it.reponse == null }

    fun libelleDemande(d: LslLivretDemande): String = if (d.reponse == null) "En attente de réponse" else "Réponse reçue"

    fun intentionAppreciation(c: LslLivretSaisieBody) =
        "lsl-appreciation:${c.coursId}:${c.eleveId}:${c.version}:${c.valider}:${c.texte}"

    fun intentionDemande(eleveId: String, c: LslLivretTexteBody) = "lsl-explication:$eleveId:${c.texte}"
}

// ---------- Appels ----------

suspend fun ApiClient.lslMesCours(): List<LslLivretCours> =
    get("/lsl/mes-cours", ListSerializer(LslLivretCours.serializer()))

/** Réponse `{}` (200) : seule l'issue compte ; clé d'idempotence rejouée en cas de doute. */
suspend fun ApiClient.lslEnregistrerAppreciation(corps: LslLivretSaisieBody, cle: String? = null) {
    postSansReponse("/lsl/appreciations", json.encodeToString(LslLivretSaisieBody.serializer(), corps), cle)
}

suspend fun ApiClient.lslMoi(): List<LslLivretMoi> =
    get("/lsl/moi", ListSerializer(LslLivretMoi.serializer()))

suspend fun ApiClient.lslDemanderExplication(eleveId: String, corps: LslLivretTexteBody, cle: String? = null) {
    postSansReponse("/lsl/eleves/${ApiClient.seg(eleveId)}/explications", json.encodeToString(LslLivretTexteBody.serializer(), corps), cle)
}

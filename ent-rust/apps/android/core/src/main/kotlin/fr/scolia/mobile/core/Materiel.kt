package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Matériel (socle 44, lot M6) : scan d'une étiquette et signalement de panne ----------
// Sources : `ent-db/src/materiel_m1.rs` (`BienVue`, `InterventionSaisie`, `InterventionVue`), conception
// `docs/socles/44_MATERIEL.md`. Le serveur décide de tout (droits, doublons, états) ; prêts, inventaire, réservations
// et file de suivi restent sur le web (D-003). Aucun nom de personne dans ces données.

/** `GET /materiel/biens/scan?etiquette=` : le bien désigné par l'étiquette (jamais l'emprunteur : `prete` seulement). */
@Serializable
data class BienScanne(
    val id: String,
    val etiquette: String,
    val categorie: String,
    val libelle: String,
    @SerialName("numero_serie") val numeroSerie: String? = null,
    @SerialName("acquis_le") val acquisLe: String? = null,
    @SerialName("lieu_libelle") val lieuLibelle: String? = null,
    /** `en_service`, `en_reparation`, `perdu` ou `reforme`. */
    val etat: String,
    val version: Int = 0,
    val reservable: Boolean = false,
    val prete: Boolean = false,
)

/** Corps de `POST /materiel/interventions` : un bien OU un lieu, une nature, une urgence, une description. */
@Serializable
data class SignalementMaterielBody(
    @SerialName("bien_id") val bienId: String? = null,
    @SerialName("lieu_libelle") val lieuLibelle: String? = null,
    val nature: String,
    val urgence: String,
    val description: String,
    @SerialName("salle_code") val salleCode: String? = null,
)

/** Une demande d'intervention (`POST` et `GET /materiel/interventions`) ; `mienne` distingue celles du compte. */
@Serializable
data class DemandeMateriel(
    val id: String,
    @SerialName("bien_id") val bienId: String? = null,
    @SerialName("lieu_libelle") val lieuLibelle: String? = null,
    val nature: String,
    val urgence: String,
    val description: String,
    /** `ouverte`, `en_cours`, `resolue` ou `refusee`. */
    val etat: String,
    val version: Int = 0,
    @SerialName("cree_le") val creeLe: String,
    val mienne: Boolean = false,
    @SerialName("salle_id") val salleId: String? = null,
    @SerialName("salle_fermee") val salleFermee: Boolean = false,
)

/** `GET /materiel/traitements` : une demande ouverte vue par qui la traite (l'agent : celles qu'on lui confie). */
@Serializable
data class TraitementMateriel(
    val id: String,
    val ou: String = "",
    val description: String = "",
    val urgence: String = "normale",
    @SerialName("en_retard") val enRetard: Boolean = false,
    @SerialName("affecte_user_id") val affecteUserId: String? = null,
    @SerialName("affecte_nom") val affecteNom: String? = null,
    @SerialName("attente_motif") val attenteMotif: String? = null,
    @SerialName("temps_minutes") val tempsMinutes: Int? = null,
    @SerialName("cout_centimes") val coutCentimes: Long? = null,
    @SerialName("transmise_a") val transmiseA: String? = null,
)

/** La ligne entière est renvoyée : ce que le téléphone ne modifie pas est repris tel quel. */
@Serializable
data class TraitementMaterielBody(
    @SerialName("affecte_user_id") val affecteUserId: String?,
    @SerialName("attente_motif") val attenteMotif: String,
    @SerialName("temps_minutes") val tempsMinutes: Int?,
    @SerialName("cout_centimes") val coutCentimes: Long?,
    @SerialName("transmise_a") val transmiseA: String,
)

fun TraitementMateriel.corps(attente: String, temps: Int?): TraitementMaterielBody =
    TraitementMaterielBody(affecteUserId, attente.trim(), temps, coutCentimes, transmiseA.orEmpty())

suspend fun ApiClient.traitementsMateriel(): List<TraitementMateriel> =
    get("/materiel/traitements", ListSerializer(TraitementMateriel.serializer()))

suspend fun ApiClient.traiterDemandeMateriel(id: String, corps: TraitementMaterielBody, cle: String? = null) {
    envoyerSansReponse("POST", "/materiel/interventions/${ApiClient.seg(id)}/traitement", json.encodeToString(TraitementMaterielBody.serializer(), corps), cle)
}

/** `GET /materiel/inventaires` (gestionnaire) : le premier peut être ouvert. */
@Serializable
data class InventaireMateriel(val id: String, val libelle: String, val statut: String, val attendus: Long = 0, val pointes: Long = 0)

@Serializable
data class PointageMaterielBody(val etiquette: String)

@Serializable
data class PointageMateriel(val etiquette: String, val libelle: String, val deja: Boolean = false, @SerialName("a_examiner") val aExaminer: Boolean = false) {
    val message: String
        get() = "$etiquette · $libelle : " + when {
            aExaminer -> "pointé, mais noté perdu ou sorti : à examiner"
            deja -> "déjà pointé"
            else -> "pointé"
        }
}

suspend fun ApiClient.inventairesMateriel(): List<InventaireMateriel> = get("/materiel/inventaires", ListSerializer(InventaireMateriel.serializer()))

suspend fun ApiClient.pointerMateriel(inventaireId: String, etiquette: String, cle: String? = null): PointageMateriel =
    post("/materiel/inventaires/${ApiClient.seg(inventaireId)}/pointer", json.encodeToString(PointageMaterielBody.serializer(), PointageMaterielBody(etiquette)), PointageMateriel.serializer(), cle = cle)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Materiel {
    const val DESCRIPTION_MAX = 1000
    const val ETIQUETTE_MAX = 60
    const val LIEU_MAX = 120
    const val PREFIXE_CODE = "MAT:"

    /** Code affiché dans une salle (RM4) : `SALLE:<code>`. */
    const val PREFIXE_SALLE = "SALLE:"

    fun salleDuCode(code: String): String? {
        val t = code.trim()
        if (!t.startsWith(PREFIXE_SALLE)) return null
        val c = t.removePrefix(PREFIXE_SALLE).trim()
        return c.takeIf { it.length in 1..60 && it.none { x -> x.isISOControl() } }
    }

    /** Après une erreur de transport l'issue est incertaine : renvoyer sans rien changer rejoue la même clé. */
    const val MESSAGE_COUPURE = "La connexion a échoué : la demande n'est peut-être pas partie. Renvoyez-la sans modifier le texte (elle ne sera pas enregistrée deux fois) ou ouvrez « Mes demandes » pour vérifier."

    val NATURES = listOf("panne", "besoin", "securite")
    val URGENCES = listOf("basse", "normale", "haute")

    private fun net(s: String): String = buildString {
        s.replace("\r\n", "\n").replace('\r', '\n').forEach { c -> append(if (c != '\n' && c.isISOControl()) ' ' else c) }
    }.trim()

    private fun longueur(s: String): Int = net(s).let { it.codePointCount(0, it.length) }

    /**
     * Étiquette contenue dans un code lu à la caméra (`MAT:<étiquette>`, contenu des étiquettes imprimées, lot M4).
     * Un autre contenu (QR d'invitation, code-barres du commerce…) n'est pas une étiquette : `null`.
     */
    fun etiquetteDuCode(code: String): String? {
        val t = code.trim()
        if (!t.startsWith(PREFIXE_CODE, ignoreCase = false)) return null
        return etiquetteSaisie(t.removePrefix(PREFIXE_CODE))
    }

    /** Étiquette saisie à la main (ou issue d'un code) : 1 à 60 caractères, sans caractère de contrôle ; sinon `null`. */
    fun etiquetteSaisie(saisie: String): String? {
        val t = saisie.trim()
        val n = t.codePointCount(0, t.length)
        return if (n in 1..ETIQUETTE_MAX && t.none { it.isISOControl() }) t else null
    }

    fun erreurDescription(description: String): String? {
        val n = longueur(description)
        return when {
            n == 0 -> "Décrivez en une phrase ce qui ne va pas."
            n > DESCRIPTION_MAX -> "Une description de $DESCRIPTION_MAX caractères au plus."
            else -> null
        }
    }

    fun erreurLieu(lieu: String): String? {
        val n = longueur(lieu)
        return when {
            n == 0 -> "Indiquez où se trouve le problème."
            n > LIEU_MAX -> "Un lieu de $LIEU_MAX caractères au plus."
            else -> null
        }
    }

    /** Demande sur un bien scanné. */
    fun corpsBien(bienId: String, nature: String, urgence: String, description: String) =
        SignalementMaterielBody(bienId = bienId, nature = nature, urgence = urgence, description = net(description))

    /** Demande sur un lieu (objet absent de l'inventaire : fuite, prise arrachée…). */
    fun corpsLieu(lieu: String, nature: String, urgence: String, description: String, salle: String? = null) =
        SignalementMaterielBody(
            lieuLibelle = net(lieu).takeIf { it.isNotEmpty() },
            nature = nature,
            urgence = urgence,
            description = net(description),
            salleCode = salle,
        )

    /** Intention d'écriture : le même contenu, la même intention (clé d'idempotence gardée après un échec incertain). */
    fun intention(c: SignalementMaterielBody): String =
        "materiel:${c.bienId.orEmpty()}\u001F${c.lieuLibelle.orEmpty()}\u001F${c.nature}\u001F${c.urgence}\u001F${c.description}\u001F${c.salleCode.orEmpty()}"

    fun libelleNature(n: String) = when (n) {
        "panne" -> "Panne"
        "besoin" -> "Besoin"
        "securite" -> "Risque de sécurité"
        else -> n
    }

    fun libelleUrgence(u: String) = when (u) {
        "basse" -> "Peut attendre"
        "normale" -> "Normale"
        "haute" -> "Urgente"
        else -> u
    }

    fun libelleEtatDemande(e: String) = when (e) {
        "ouverte" -> "Reçue, en attente"
        "en_cours" -> "En cours de traitement"
        "resolue" -> "Résolue"
        "refusee" -> "Refusée"
        else -> e
    }

    fun libelleEtatBien(e: String) = when (e) {
        "en_service" -> "En service"
        "en_reparation" -> "En réparation"
        "perdu" -> "Déclaré perdu"
        "reforme" -> "Réformé"
        else -> e
    }

    fun libelleCategorie(c: String) = when (c) {
        "informatique" -> "Informatique"
        "audiovisuel" -> "Audiovisuel"
        "manuel" -> "Manuel"
        "cle" -> "Clé"
        "sport" -> "Sport"
        "laboratoire" -> "Laboratoire"
        "mobilier" -> "Mobilier"
        "autre" -> "Autre"
        else -> c
    }
}

// ---------- Appels ----------

/** Un bien inconnu de l'établissement répond 404 (le serveur ne distingue pas un autre établissement). */
suspend fun ApiClient.bienParEtiquette(etiquette: String): BienScanne =
    get("/materiel/biens/scan?etiquette=${ApiClient.q(etiquette)}", BienScanne.serializer())

suspend fun ApiClient.signalerMateriel(corps: SignalementMaterielBody, cle: String? = null): DemandeMateriel =
    post(
        "/materiel/interventions",
        json.encodeToString(SignalementMaterielBody.serializer(), corps),
        DemandeMateriel.serializer(),
        cle = cle,
    )

/** « Toujours en panne » : rouvre une demande résolue (le serveur refuse au-delà de 30 jours). */
suspend fun ApiClient.rouvrirDemandeMateriel(id: String): DemandeMateriel =
    post("/materiel/interventions/$id/reouverture", "{}", DemandeMateriel.serializer())

/** Mes demandes (le serveur ne rend que celles du compte pour le personnel sans droit de gestion). */
suspend fun ApiClient.mesDemandesMateriel(): List<DemandeMateriel> =
    get("/materiel/interventions", ListSerializer(DemandeMateriel.serializer()))

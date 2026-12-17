package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Accueil (socle 14, lot AC7) : registre des visiteurs, arrivée et départ ----------
// Sources : `ent-types/src/accueil.rs` (`VisiteSaisieDto`, `VisiteDto`, `VisiteursPresentsDto`), `ent-db/src/accueil_ac0.rs`
// (règles R-AC1 à R-AC5), conception `docs/socles/14_ACCUEIL_SURETE.md`. Le serveur décide de tout (droit
// `accueil.visiteurs`, bornes, heure d'arrivée et de départ : toujours celle du serveur). Relecture du registre (droit
// distinct, journalisée), export et remise d'un élève restent sur le web (D-003). Ce sont des noms d'adultes : jamais
// gardés en cache sur l'appareil (lecture directe, pas de copie hors ligne).

/** Une visite du registre (`VisiteDto`). Nom et prénom absents une fois la visite anonymisée (6 mois). */
@Serializable
data class VisiteAccueil(
    val id: String,
    val nom: String? = null,
    val prenom: String? = null,
    val organisme: String? = null,
    val motif: String,
    @SerialName("visite_user_id") val visiteUserId: String? = null,
    @SerialName("service_visite") val serviceVisite: String? = null,
    @SerialName("badge_numero") val badgeNumero: String? = null,
    @SerialName("piece_verifiee") val pieceVerifiee: Boolean = false,
    @SerialName("nb_accompagnants") val nbAccompagnants: Int = 0,
    @SerialName("arrivee_le") val arriveeLe: String,
    @SerialName("depart_le") val departLe: String? = null,
    val anonymisee: Boolean = false,
)

/**
 * `GET /accueil/visites/presents` : qui est dans l'établissement. Une visite ouverte depuis plus de 18 h n'est plus
 * comptée « sur site » : elle figure dans `depart_non_enregistre` (à régulariser par l'accueil, sur le web).
 */
@Serializable
data class VisiteursPresents(
    @SerialName("produite_le") val produiteLe: String,
    /** Visiteurs plus accompagnants. */
    val personnes: Int = 0,
    val visites: List<VisiteAccueil> = emptyList(),
    @SerialName("depart_non_enregistre") val departNonEnregistre: List<VisiteAccueil> = emptyList(),
)

/** Corps de `POST /accueil/visites`. L'heure d'arrivée est celle du serveur. */
@Serializable
data class ArriveeVisiteurBody(
    val nom: String,
    val prenom: String,
    val organisme: String? = null,
    val motif: String,
    @SerialName("service_visite") val serviceVisite: String? = null,
    @SerialName("badge_numero") val badgeNumero: String? = null,
    @SerialName("piece_verifiee") val pieceVerifiee: Boolean = false,
    @SerialName("nb_accompagnants") val nbAccompagnants: Int = 0,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide (mêmes bornes, pour guider). */
object Visiteurs {
    val MODULE = Module("VISITEURS", "Visiteurs", 121, "personne")

    /** L'accueil, le secrétariat, la vie scolaire et la direction tiennent le registre (`accueil.visiteurs`, portée établissement). */
    val DECLARATION: DeclarationModule = declarer(MODULE, 12) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("accueil.visiteurs") }

    const val NOM_MAX = 100
    const val ORGANISME_MAX = 120
    const val SERVICE_MAX = 80
    const val BADGE_MAX = 20
    const val ACCOMPAGNANTS_MAX = 50

    /** Après une erreur de transport l'issue est incertaine : renvoyer sans rien changer rejoue la même clé. */
    const val MESSAGE_COUPURE = "La connexion a échoué : l'arrivée n'est peut-être pas enregistrée. Renvoyez-la sans modifier le formulaire (elle ne sera pas enregistrée deux fois) ou rouvrez la liste des présents pour vérifier."

    val MOTIFS = listOf(
        "rendez_vous", "parent", "candidat_famille", "livraison", "prestataire", "intervenant", "inspection", "officiel", "autre",
    )

    private fun net(s: String): String = buildString {
        s.forEach { c -> append(if (c.isISOControl()) ' ' else c) }
    }.trim().replace(Regex(" {2,}"), " ")

    private fun longueur(s: String): Int = net(s).let { it.codePointCount(0, it.length) }

    fun erreurNom(nom: String): String? = when {
        longueur(nom) == 0 -> "Indiquez le nom."
        longueur(nom) > NOM_MAX -> "Un nom de $NOM_MAX caractères au plus."
        else -> null
    }

    fun erreurPrenom(prenom: String): String? = when {
        longueur(prenom) == 0 -> "Indiquez le prénom."
        longueur(prenom) > NOM_MAX -> "Un prénom de $NOM_MAX caractères au plus."
        else -> null
    }

    fun erreurOrganisme(organisme: String): String? =
        if (longueur(organisme) > ORGANISME_MAX) "Un organisme de $ORGANISME_MAX caractères au plus." else null

    fun erreurService(service: String): String? = when {
        longueur(service) == 0 -> "Indiquez la personne ou le service visité."
        longueur(service) > SERVICE_MAX -> "$SERVICE_MAX caractères au plus."
        else -> null
    }

    /** Badge : 20 caractères au plus, lettres, chiffres, espace et tiret (comme la contrainte du serveur). */
    fun erreurBadge(badge: String): String? {
        val t = badge.trim()
        if (t.isEmpty()) return null
        val ok = t.codePointCount(0, t.length) <= BADGE_MAX && t.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == ' ' || it == '-' }
        return if (ok) null else "Badge : $BADGE_MAX caractères au plus, lettres, chiffres, espace et tiret."
    }

    /** Accompagnants saisis en clair : entier de 0 à 50 (vide = 0), sinon `null`. */
    fun accompagnants(saisie: String): Int? {
        val t = saisie.trim()
        if (t.isEmpty()) return 0
        val n = t.toIntOrNull() ?: return null
        return if (n in 0..ACCOMPAGNANTS_MAX) n else null
    }

    fun erreurAccompagnants(saisie: String): String? =
        if (accompagnants(saisie) == null) "Un nombre de 0 à $ACCOMPAGNANTS_MAX." else null

    /** Corps d'une arrivée ; champs facultatifs vides = non envoyés. */
    fun corps(
        nom: String, prenom: String, organisme: String, motif: String, service: String, badge: String,
        pieceVue: Boolean, accompagnants: String,
    ) = ArriveeVisiteurBody(
        nom = net(nom),
        prenom = net(prenom),
        organisme = net(organisme).ifEmpty { null },
        motif = motif,
        serviceVisite = net(service).ifEmpty { null },
        badgeNumero = badge.trim().ifEmpty { null },
        pieceVerifiee = pieceVue,
        nbAccompagnants = accompagnants(accompagnants) ?: 0,
    )

    /** Intention d'écriture : le même contenu, la même intention (clé d'idempotence gardée après un échec incertain). */
    fun intention(c: ArriveeVisiteurBody): String =
        "visiteur:${c.nom}\u001F${c.prenom}\u001F${c.organisme.orEmpty()}\u001F${c.motif}\u001F${c.serviceVisite.orEmpty()}" +
            "\u001F${c.badgeNumero.orEmpty()}\u001F${c.pieceVerifiee}\u001F${c.nbAccompagnants}"

    fun intentionDepart(id: String): String = "visiteur-depart:$id"

    /** « Prénom Nom », ou « Visiteur anonymisé » une fois l'identité effacée. */
    fun identite(v: VisiteAccueil): String =
        if (v.anonymisee || (v.nom == null && v.prenom == null)) "Visiteur anonymisé"
        else listOfNotNull(v.prenom, v.nom).joinToString(" ")

    /** Deuxième ligne : motif, personne ou service visité, accompagnants, badge. */
    fun detail(v: VisiteAccueil): String = listOfNotNull(
        libelleMotif(v.motif),
        v.organisme,
        v.serviceVisite?.let { "pour $it" },
        if (v.nbAccompagnants > 0) "+${v.nbAccompagnants} accompagnant${if (v.nbAccompagnants > 1) "s" else ""}" else null,
        v.badgeNumero?.let { "badge $it" },
    ).joinToString(" · ")

    /** Heure de l'arrivée (`2027-03-01T08:05:00Z` → `08:05`, heure de l'appareil) ; le texte brut si illisible. */
    fun heure(iso: String, fuseau: java.time.ZoneId = java.time.ZoneId.systemDefault()): String =
        try {
            java.time.OffsetDateTime.parse(iso).atZoneSameInstant(fuseau).toLocalTime().let { "%02d:%02d".format(it.hour, it.minute) }
        } catch (e: Exception) {
            iso
        }

    fun libelleMotif(m: String) = when (m) {
        "rendez_vous" -> "Rendez-vous"
        "parent" -> "Parent"
        "candidat_famille" -> "Famille candidate"
        "livraison" -> "Livraison"
        "prestataire" -> "Prestataire"
        "intervenant" -> "Intervenant"
        "inspection" -> "Inspection"
        "officiel" -> "Visite officielle"
        "autre" -> "Autre"
        else -> m
    }
}

// ---------- Appels ----------

/** Les visiteurs présents (réponse sans cache côté serveur ; l'appli n'en garde aucune copie). */
suspend fun ApiClient.visiteursPresents(): VisiteursPresents =
    get("/accueil/visites/presents", VisiteursPresents.serializer())

suspend fun ApiClient.enregistrerArrivee(corps: ArriveeVisiteurBody, cle: String? = null): VisiteAccueil =
    post(
        "/accueil/visites",
        json.encodeToString(ArriveeVisiteurBody.serializer(), corps),
        VisiteAccueil.serializer(),
        cle = cle,
    )

/** Départ à l'heure du serveur ; une seule fois par visite (un second départ est refusé par le serveur). */
suspend fun ApiClient.enregistrerDepart(id: String, cle: String? = null): VisiteAccueil =
    post("/accueil/visites/${ApiClient.q(id)}/depart", "{}", VisiteAccueil.serializer(), cle = cle)

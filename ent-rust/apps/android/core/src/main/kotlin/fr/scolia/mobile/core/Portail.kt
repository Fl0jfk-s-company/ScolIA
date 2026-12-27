package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- « Aujourd'hui » et « Mon accueil » (socle 29, P8 à P16) ----------
// Sources : `ent-types/src/portail.rs` et `portail_perso.rs` ; routes `/portail/*` et `/retours`. La page est composée et traduite
// par le serveur, sous les droits de la personne : l'appli affiche, sans rien assembler. L'accueil est gardé chiffré 24 h au plus
// (consultation sans réseau, heure affichée), effacé à la déconnexion et à la révocation. Rappels et réglages : jamais en cache.

@Serializable
data class LienAccueil(val libelle: String = "", val lien: String = "")

@Serializable
data class LigneAccueil(val libelle: String = "", val detail: String? = null, val ton: String = "neutre")

@Serializable
data class TuileAccueil(
    val code: String,
    val titre: String = "",
    val etat: String = "ok",
    val principal: String? = null,
    val nombre: Long? = null,
    val lignes: List<LigneAccueil> = emptyList(),
)

@Serializable
data class BandeauAccueil(val code: String, val gravite: String = "info", val texte: String = "")

@Serializable
data class AlerteAccueil(val consigne: String = "")

@Serializable
data class PageAujourdhui(
    val jour: String = "",
    val tuiles: List<TuileAccueil> = emptyList(),
    val bandeaux: List<BandeauAccueil> = emptyList(),
    @SerialName("bandeaux_replies") val bandeauxReplies: List<BandeauAccueil> = emptyList(),
    val alerte: AlerteAccueil? = null,
    val liens: List<LienAccueil> = emptyList(),
    @SerialName("mode_discret") val modeDiscret: Boolean = false,
    val langue: String = "fr",
)

@Serializable
data class PhraseTraduite(val fr: String, val traduction: String)

@Serializable
data class Dictionnaire(
    val langue: String = "fr",
    @SerialName("droite_a_gauche") val droiteAGauche: Boolean = false,
    val phrases: List<PhraseTraduite> = emptyList(),
)

@Serializable
data class LanguePortail(val code: String, val nom: String = "")

@Serializable
data class PreferencesPortail(
    @SerialName("mode_discret") val modeDiscret: Boolean = false,
    val langue: String = "fr",
    val langues: List<LanguePortail> = emptyList(),
    @SerialName("ia_exclue") val iaExclue: Boolean = false,
    @SerialName("mesure_refusee") val mesureRefusee: Boolean = false,
)

/** Un champ absent ne change rien : l'ordre des tuiles se règle sur le web. */
@Serializable
data class ReglerPortail(
    @SerialName("mode_discret") val modeDiscret: Boolean? = null,
    val langue: String? = null,
    @SerialName("ia_exclue") val iaExclue: Boolean? = null,
    @SerialName("mesure_refusee") val mesureRefusee: Boolean? = null,
)

@Serializable
data class RappelPersonnel(
    val id: String,
    val texte: String = "",
    @SerialName("echeance_le") val echeanceLe: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
    val eleve: String? = null,
    val fait: Boolean = false,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

@Serializable
data class EcrireRappel(
    val texte: String,
    @SerialName("echeance_le") val echeanceLe: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
    val fait: Boolean = false,
)

@Serializable
data class RetourUtilisateur(
    val id: String,
    val nature: String = "",
    val texte: String = "",
    val etat: String = "",
    val reponse: String? = null,
)

@Serializable
data class EnvoyerRetour(val nature: String, val ecran: String, val texte: String)

@Serializable
data class CompterEcran(val ecran: String, val support: String = "mobile")

object Portail {
    val MODULE = Module("MON_ACCUEIL", "Mon accueil", 154, "accueil")

    /** Tous les profils : chacun règle son accueil et tient ses rappels. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { true }

    const val CHEMIN = "/portail/aujourdhui"
    const val RAPPEL_MAX = 140
    const val MENTION_ACCESSIBILITE = "Accessibilité : non conforme"
    const val AUCUN_RAPPEL = "Aucun rappel. Notez ici ce que vous voulez retrouver."
    const val MERCI = "Merci, votre message est transmis à l'établissement."

    val NATURES = listOf("probleme" to "Un problème", "idee" to "Une idée", "accessibilite" to "Un défaut d'accessibilité")

    /** Le détail ou les seuls nombres, demandé pour cette fois ; `null` : le réglage de la personne. */
    fun chemin(discret: Boolean?): String = if (discret == null) CHEMIN else "$CHEMIN?discret=$discret"

    /** Texte d'une tuile : son information principale, ou ce qui l'empêche de s'afficher. */
    fun principal(t: TuileAccueil): String =
        if (t.etat == "indisponible") "Indisponible pour le moment." else t.principal.orEmpty()

    /** La cantine, les notes… ont déjà leur écran ; une tuile sans rien à dire n'encombre pas le téléphone. */
    fun utiles(p: PageAujourdhui): List<TuileAccueil> = p.tuiles.filter { principal(it).isNotBlank() || it.lignes.isNotEmpty() }

    fun prefixe(gravite: String): String = when (gravite) {
        "securite" -> "Sécurité"
        "attention" -> "Attention"
        else -> "Information"
    }

    fun boutonDetail(discret: Boolean): String = if (discret) "Afficher le détail" else "Masquer le détail"

    fun libelleEtatRetour(e: String): String = when (e) {
        "en_cours" -> "En cours"
        "resolu" -> "Résolu"
        "ecarte" -> "Sans suite"
        else -> "Reçu"
    }

    fun rappelValide(texte: String): String? = texte.trim().takeIf { it.isNotEmpty() && it.length <= RAPPEL_MAX }

    /** `JJ/MM/AAAA` saisi → `AAAA-MM-JJ` ; vide : pas d'échéance ; illisible : `Result` en échec. */
    fun date(saisie: String): Result<String?> {
        val s = saisie.trim()
        if (s.isEmpty()) return Result.success(null)
        return runCatching {
            val (j, m, a) = s.split('/').also { require(it.size == 3) }.map { it.toInt() }
            java.time.LocalDate.of(a, m, j).toString()
        }
    }

    fun detailRappel(r: RappelPersonnel): String = buildList {
        AFaire.echeance(r.echeanceLe)?.let { add(if (r.enRetard) "En retard depuis le $it" else "Pour le $it") }
        r.eleve?.let { add(it) }
    }.joinToString(" · ")

    fun basculer(r: RappelPersonnel) = EcrireRappel(r.texte, r.echeanceLe, r.eleveId, !r.fait)

    /** Titre d'un module dans la langue choisie ; une phrase inconnue reste en français. */
    fun traduire(d: Dictionnaire?, fr: String): String = d?.phrases?.firstOrNull { it.fr == fr }?.traduction ?: fr

    /** Texte du widget : un nombre, jamais un nom (l'écran verrouillé se lit par-dessus l'épaule). */
    fun texteWidget(nombre: Long?): String = when {
        nombre == null -> "Ouvrez ScolIA pour mettre à jour"
        nombre <= 0L -> "Rien à faire"
        nombre == 1L -> "1 chose à faire"
        else -> "$nombre choses à faire"
    }
}

suspend fun ApiClient.dictionnairePortail(): Dictionnaire = get("/portail/langue", Dictionnaire.serializer())

suspend fun ApiClient.accueilAujourdhui(): PageAujourdhui = get(Portail.CHEMIN, PageAujourdhui.serializer())

suspend fun ApiClient.preferencesPortail(): PreferencesPortail = get("/portail/preferences", PreferencesPortail.serializer())

suspend fun ApiClient.reglerPortail(corps: ReglerPortail, cle: String? = null): PreferencesPortail =
    put("/portail/preferences", json.encodeToString(ReglerPortail.serializer(), corps), PreferencesPortail.serializer(), cle = cle)

/** Compte une ouverture de l'appli : aucun identifiant, le serveur ne garde qu'un nombre par jour (et rien si c'est refusé). */
suspend fun ApiClient.mesurerPortail(ecran: String) =
    postSansReponse("/portail/audience", json.encodeToString(CompterEcran.serializer(), CompterEcran(ecran)))

suspend fun ApiClient.mesRappels(): List<RappelPersonnel> = get("/portail/rappels", ListSerializer(RappelPersonnel.serializer()))

suspend fun ApiClient.creerRappel(corps: EcrireRappel, cle: String? = null): List<RappelPersonnel> =
    post("/portail/rappels", json.encodeToString(EcrireRappel.serializer(), corps), ListSerializer(RappelPersonnel.serializer()), cle = cle)

suspend fun ApiClient.modifierRappel(id: String, corps: EcrireRappel, cle: String? = null) =
    envoyerSansReponse("PUT", "/portail/rappels/${ApiClient.seg(id)}", json.encodeToString(EcrireRappel.serializer(), corps), cle)

suspend fun ApiClient.supprimerRappel(id: String) = deleteSansReponse("/portail/rappels/${ApiClient.seg(id)}")

suspend fun ApiClient.mesRetours(): List<RetourUtilisateur> = get("/retours", ListSerializer(RetourUtilisateur.serializer()))

suspend fun ApiClient.envoyerRetour(corps: EnvoyerRetour, cle: String? = null) =
    postSansReponse("/retours", json.encodeToString(EnvoyerRetour.serializer(), corps), cle)

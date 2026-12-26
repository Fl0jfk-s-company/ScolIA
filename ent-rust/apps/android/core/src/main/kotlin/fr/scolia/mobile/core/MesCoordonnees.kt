package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// « Mes coordonnées » (socle 4, lot A2) : la personne tient elle-même à jour ses coordonnées (e-mail, téléphones, adresse) :
// lire, ajouter, remplacer, choisir les usages, retirer. Sources : `ent-types/src/dossier.rs` (`CoordonneeDto`, `CoordonneesDto`,
// `CoordonneeBody`, `CoordonneeRemplacementBody`, `CoordonneeRetraitBody`, `CoordonneeUsagesBody`) ; routes `/dossier/moi/coordonnees*`.
// Le serveur décide de tout : normalisation des numéros (E.164), vérification de possession, droits (famille, élève majeur,
// personnel), historique. L'appli ne copie que les listes fermées et les bornes de saisie. Jamais gardé hors ligne.
// La vérification par code et l'historique restent sur le web.

@Serializable
data class Coordonnee(
    val id: String,
    @SerialName("type_") val type: String,
    val valeur: String,
    val libelle: String? = null,
    val usages: List<String> = emptyList(),
    val principal: Boolean = false,
    @SerialName("verifiee_le") val verifieeLe: String? = null,
    @SerialName("a_verifier") val aVerifier: Boolean = false,
    val du: String = "",
    val au: String? = null,
)

@Serializable
data class CoordonneesLues(
    val coordonnees: List<Coordonnee> = emptyList(),
    @SerialName("adresses_masquees") val adressesMasquees: Boolean = false,
)

@Serializable
data class CoordonneeSaisie(
    @SerialName("type_") val type: String,
    val valeur: String,
    val libelle: String? = null,
    val usages: List<String> = emptyList(),
)

@Serializable
data class CoordonneeRemplacement(val valeur: String, val nature: String = "remplacement")

@Serializable
data class CoordonneeUsages(val usages: List<String>, val principal: Boolean = false)

object MesCoordonnees {
    val MODULE = Module("MES_COORDONNEES", "Mes coordonnées", 151, "personne")

    /** Famille et élève : le serveur refuse l'élève mineur ; le personnel les tient sur le web. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val VALEUR_MAX = 200
    const val LIBELLE_MAX = 80

    /** Types proposés, dans l'ordre du web. */
    val TYPES = listOf(
        "email" to "Adresse e-mail",
        "mobile" to "Téléphone mobile",
        "fixe" to "Téléphone fixe",
        "professionnel" to "Téléphone professionnel",
        "adresse" to "Adresse postale",
    )

    val USAGES = listOf(
        "notifications" to "Recevoir les notifications",
        "urgence" to "Me joindre en cas d'urgence",
        "facturation" to "Facturation",
    )

    const val AJOUTEE = "La coordonnée est ajoutée."
    const val REMPLACEE = "La coordonnée est remplacée."
    const val USAGES_ENREGISTRES = "Les usages sont enregistrés."
    const val RETIREE = "La coordonnée est retirée."
    const val AUCUNE = "Aucune coordonnée enregistrée."
    const val MENTION_WEB = "La vérification par code et l'historique des changements se font sur le web."

    fun libelleType(t: String): String = TYPES.firstOrNull { it.first == t }?.second ?: "Autre coordonnée"

    fun libelleUsage(u: String): String = when (u) {
        "connexion" -> "Connexion à mon compte"
        else -> USAGES.firstOrNull { it.first == u }?.second ?: "Usage inconnu"
    }

    fun libelleVerification(c: Coordonnee): String = when {
        c.aVerifier -> "À vérifier : la valeur n'a pas pu être contrôlée"
        c.verifieeLe != null -> "Vérifiée"
        else -> "Déclarée, non vérifiée"
    }

    /** Les coordonnées en vigueur (sans date de fin), par type, les principales d'abord. */
    fun enVigueur(l: List<Coordonnee>): List<Coordonnee> =
        l.filter { it.au == null }.sortedWith(compareBy<Coordonnee> { it.type }.thenBy { !it.principal }.thenBy { it.du }.thenBy { it.id })

    /** Valeur nettoyée, ou `null` si vide ou trop longue (le serveur reste juge du format). */
    fun valeur(texte: String): String? = texte.trim().takeIf { it.isNotEmpty() && it.length <= VALEUR_MAX }

    fun libelle(texte: String): String? = texte.trim().takeIf { it.isNotEmpty() }

    fun libelleValide(texte: String): Boolean = texte.trim().length <= LIBELLE_MAX

    fun saisie(type: String, valeur: String, libelle: String, usages: List<String>): CoordonneeSaisie? {
        if (TYPES.none { it.first == type } || !libelleValide(libelle)) return null
        val v = valeur(valeur) ?: return null
        return CoordonneeSaisie(type, v, libelle(libelle), usages.filter { u -> USAGES.any { it.first == u } })
    }

    /** Usages modifiables : `connexion` est celui du compte, jamais renvoyé par l'appli. */
    fun usagesModifiables(c: Coordonnee): List<String> = c.usages.filter { u -> USAGES.any { it.first == u } }

    fun basculer(usages: List<String>, usage: String): List<String> =
        if (usage in usages) usages - usage else usages + usage

    fun intention(verbe: String, cle: String): String = "mes-coordonnees-$verbe:$cle"

    // Toute la saisie fait partie de l'intention : la corriger après un échec réseau est un autre geste (autre clé).
    fun intentionAjouter(s: CoordonneeSaisie): String =
        intention("ajouter", listOf(s.type, s.valeur, s.libelle.orEmpty(), s.usages.sorted().joinToString(",")).joinToString("\u001F"))

    fun familleRemplacer(id: String): String = intention("remplacer", "$id:")
    fun intentionRemplacer(id: String, r: CoordonneeRemplacement): String = familleRemplacer(id) + r.nature + "\u001F" + r.valeur
    fun familleUsages(id: String): String = intention("usages", "$id:")
    fun intentionUsages(id: String, u: CoordonneeUsages): String = familleUsages(id) + u.usages.sorted().joinToString(",") + "\u001F" + u.principal
}

suspend fun ApiClient.mesCoordonnees(): CoordonneesLues = get("/dossier/moi/coordonnees", CoordonneesLues.serializer())

suspend fun ApiClient.ajouterCoordonnee(corps: CoordonneeSaisie, cle: String? = null): Coordonnee =
    post("/dossier/moi/coordonnees", json.encodeToString(CoordonneeSaisie.serializer(), corps), Coordonnee.serializer(), cle = cle)

suspend fun ApiClient.remplacerCoordonnee(id: String, corps: CoordonneeRemplacement, cle: String? = null): Coordonnee =
    put("/dossier/moi/coordonnees/${ApiClient.seg(id)}", json.encodeToString(CoordonneeRemplacement.serializer(), corps), Coordonnee.serializer(), cle = cle)

suspend fun ApiClient.usagesCoordonnee(id: String, corps: CoordonneeUsages, cle: String? = null): Coordonnee =
    post("/dossier/moi/coordonnees/${ApiClient.seg(id)}/usages", json.encodeToString(CoordonneeUsages.serializer(), corps), Coordonnee.serializer(), cle = cle)

suspend fun ApiClient.retirerCoordonnee(id: String, cle: String? = null) {
    postSansReponse("/dossier/moi/coordonnees/${ApiClient.seg(id)}/retirer", "{}", cle)
}

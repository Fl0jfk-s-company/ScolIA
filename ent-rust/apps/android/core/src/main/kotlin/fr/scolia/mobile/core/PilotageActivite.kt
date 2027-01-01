package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Pilotage : « Mon activité » et « L'établissement en chiffres » (socle 47, lots PI7 et PI9), lecture seule ----------
// Sources : `ent-types/src/pilotage.rs` (`MonActiviteDto`, `ChiffrePublieDto`, `PublicationDto`), `ent-api/src/pilotage.rs`.
// Routes `GET /pilotage/mon-activite` (droit `pilotage.mon_activite`, la sienne seulement) et `GET /pilotage/publications`
// (tout membre connecté de l'établissement : uniquement des chiffres figés et publiés par la direction).
// Aucun chiffre n'est calculé ici : le serveur compte, la direction relit et publie (seuil et masquage appliqués avant publication).
// Publier, retirer une page et choisir les chiffres restent sur le web. Rien hors ligne : « Mon activité » est visible de soi seul.

/** Les gestes de l'agent connecté, sur l'année scolaire et le mois en cours (compteurs du serveur). */
@Serializable
data class MonActivite(
    @SerialName("appels_annee") val appelsAnnee: Long = 0,
    @SerialName("appels_mois") val appelsMois: Long = 0,
    @SerialName("cahier_annee") val cahierAnnee: Long = 0,
    @SerialName("cahier_mois") val cahierMois: Long = 0,
    @SerialName("notes_annee") val notesAnnee: Long = 0,
    @SerialName("notes_mois") val notesMois: Long = 0,
)

/** Un chiffre figé à la publication : `valeur` est déjà le texte à afficher. */
@Serializable
data class ChiffrePublie(
    @SerialName("indicateur_code") val indicateurCode: String,
    val libelle: String,
    val valeur: String,
)

/** Une page « L'établissement en chiffres » publiée par la direction (`publiee_le` et `periode` sont déjà mis en forme par le serveur). */
@Serializable
data class PublicationChiffres(
    val id: String,
    val titre: String,
    val presentation: String = "",
    @SerialName("publiee_le") val publieeLe: String,
    val periode: String,
    val chiffres: List<ChiffrePublie> = emptyList(),
)

/** Indicateur collectif d'activité des personnels ; visible de tous les personnels (activation : sur le web). */
@Serializable
data class IndicateurActivite(val code: String, val libelle: String, val actif: Boolean = false)

@Serializable
data class LigneActivite(val libelle: String, val masque: Boolean = false, val valeur: String? = null, val detail: String? = null)

/** Un indicateur et, s'il est activé et qu'on a le droit de les lire, ses valeurs collectives. */
data class ActiviteCollective(val indicateur: IndicateurActivite, val valeurs: List<LigneActivite>? = null)

object PilotageActivite {
    val MODULE = Module("PILOTAGE_ACTIVITE", "Mon activité", 89, "personne")

    /** Personnel qui a le droit de consulter sa propre activité ; le serveur ne rend jamais celle d'un autre. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("pilotage.mon_activite") }

    const val CHEMIN = "/pilotage/mon-activite"

    const val MENTION = "Visible de vous seul. Ces nombres sont comptés à l'ouverture de l'écran et ne sont enregistrés nulle part."

    /** « 12 ce mois-ci, 140 cette année », les deux nombres étant ceux du serveur. */
    fun phrase(mois: Long, annee: Long): String = "$mois ce mois-ci, $annee cette année"

    /** Les trois lignes de l'écran : libellé et phrase, dans l'ordre d'affichage. */
    fun lignes(a: MonActivite): List<Pair<String, String>> = listOf(
        "Appels faits" to phrase(a.appelsMois, a.appelsAnnee),
        "Séances renseignées au cahier de textes" to phrase(a.cahierMois, a.cahierAnnee),
        "Notes saisies" to phrase(a.notesMois, a.notesAnnee),
    )

    fun etat(i: IndicateurActivite): String = if (i.actif) "Activé" else "Désactivé"

    fun ligne(l: LigneActivite): String =
        if (l.masque) "${l.libelle} : masqué (moins de trois personnes)"
        else "${l.libelle} : ${l.valeur.orEmpty()}" + (l.detail?.let { " ($it)" } ?: "")
}

object PilotageChiffres {
    val MODULE = Module("PILOTAGE_CHIFFRES", "L'établissement en chiffres", 96, "liste")

    /**
     * Personnel qui a déjà l'accès au pilotage (`pilotage.lire`). La route est ouverte à tout compte et ne rend que des chiffres
     * publiés, mais les familles et les élèves les lisent sur la page web : le mobile ne leur ajoute pas d'entrée de menu.
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("pilotage.lire") }

    const val CHEMIN = "/pilotage/publications"

    const val VIDE = "L'établissement n'a rien publié pour le moment."

    /** Les libellés du catalogue commencent par une minuscule : la page lue par les familles la relève. */
    fun libelle(c: ChiffrePublie): String = c.libelle.replaceFirstChar { it.uppercase() }

    fun ligne(c: ChiffrePublie): String = "${libelle(c)} : ${c.valeur}"

    fun entete(p: PublicationChiffres): String = "Chiffres du ${p.periode}, publiés le ${p.publieeLe}."
}

/** Sa propre activité (droit `pilotage.mon_activite`) ; 403 pour un compte sans le droit. */
suspend fun ApiClient.monActivite(): MonActivite = get(PilotageActivite.CHEMIN, MonActivite.serializer())

/** Les pages publiées, de la plus récente à la plus ancienne (vingt au plus, ordre du serveur). */
suspend fun ApiClient.publicationsChiffres(): List<PublicationChiffres> =
    get(PilotageChiffres.CHEMIN, ListSerializer(PublicationChiffres.serializer()))

suspend fun ApiClient.indicateursActivite(): List<IndicateurActivite> =
    get("/pilotage/activite-personnels", ListSerializer(IndicateurActivite.serializer()))

/** La liste, puis les valeurs des seuls indicateurs activés ; sans le droit de les lire, la liste reste seule. */
suspend fun ApiClient.activiteCollective(): List<ActiviteCollective> = indicateursActivite().map { i ->
    if (!i.actif) {
        ActiviteCollective(i)
    } else {
        try {
            ActiviteCollective(i, get("/pilotage/activite-personnels/${ApiClient.seg(i.code)}/valeurs", ListSerializer(LigneActivite.serializer())))
        } catch (e: ErreurApi.Interdit) {
            ActiviteCollective(i)
        }
    }
}

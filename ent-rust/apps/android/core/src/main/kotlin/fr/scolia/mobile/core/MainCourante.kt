package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Accueil (socle 14, lot AC6) : main courante, inscrire un fait et lire ceux du jour ----------
// Sources : `ent-types/src/accueil.rs` (`McSaisieDto`, `McEntreeDto`, `McJourDto`), `ent-db/src/accueil_ac6.rs`
// (R-AC17 à R-AC20). Le serveur décide de tout ; l'heure d'un fait saisi sur mobile est celle du serveur. Correction,
// suite, historique et réglages restent sur le web (D-003). Aucune copie sur l'appareil.

/** Une version remplacée ou une suite (`McTraceDto`). */
@Serializable
data class TraceMainCourante(
    val categorie: String? = null,
    @SerialName("survenu_le") val survenuLe: String,
    val texte: String? = null,
    @SerialName("saisi_le") val saisiLe: String,
)

/** Un fait dans son état courant (`McEntreeDto`). */
@Serializable
data class FaitMainCourante(
    val id: String,
    val categorie: String,
    @SerialName("survenu_le") val survenuLe: String,
    val texte: String? = null,
    val personnes: List<String> = emptyList(),
    @SerialName("transmis_a") val transmisA: String? = null,
    @SerialName("saisi_le") val saisiLe: String,
    val corrigeable: Boolean = false,
    val versions: List<TraceMainCourante> = emptyList(),
    val suites: List<TraceMainCourante> = emptyList(),
)

/** `GET /accueil/main-courante`. */
@Serializable
data class MainCouranteJour(
    @SerialName("produite_le") val produiteLe: String,
    val categories: List<String> = emptyList(),
    val entrees: List<FaitMainCourante> = emptyList(),
)

/** Corps de `POST /accueil/main-courante`. */
@Serializable
data class FaitMainCouranteBody(
    val categorie: String,
    val texte: String,
    val personnes: List<String> = emptyList(),
    @SerialName("transmis_a") val transmisA: String? = null,
)

object MainCourante {
    val MODULE = Module("MAIN_COURANTE", "Main courante", 139, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE, 12) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("accueil.main_courante") }

    const val TEXTE_MAX = 500

    val PERSONNES = listOf("eleve", "parent", "personnel", "visiteur", "prestataire", "secours", "police", "inconnu")
    val DESTINATAIRES = listOf("", "direction", "cpe")

    fun net(s: String): String = buildString {
        s.forEach { c -> append(if (c.isISOControl()) ' ' else c) }
    }.trim().replace(Regex(" {2,}"), " ")

    fun erreurTexte(texte: String): String? {
        val t = net(texte)
        return when {
            t.isEmpty() -> "Décrivez le fait."
            t.codePointCount(0, t.length) > TEXTE_MAX -> "$TEXTE_MAX caractères au plus."
            else -> null
        }
    }

    fun corps(categorie: String, texte: String, personnes: Set<String>, destinataire: String) = FaitMainCouranteBody(
        categorie = categorie,
        texte = net(texte),
        personnes = PERSONNES.filter { it in personnes },
        transmisA = destinataire.ifEmpty { null },
    )

    fun intention(c: FaitMainCouranteBody): String =
        "main-courante:${c.categorie}\u001F${c.texte}\u001F${c.personnes.joinToString(",")}\u001F${c.transmisA.orEmpty()}"

    fun libelleCategorie(c: String) = when (c) {
        "incident" -> "Incident"
        "incivilite" -> "Incivilité"
        "intrusion" -> "Intrusion ou tentative"
        "objet" -> "Objet trouvé ou suspect"
        "technique" -> "Panne, clé, matériel"
        "securite" -> "Alarme, sécurité"
        "famille" -> "Appel ou passage d'une famille"
        "secours" -> "Secours ou forces de l'ordre"
        "mouvement_eleve" -> "Entrée ou sortie d'un élève"
        "autre" -> "Autre"
        else -> c
    }

    fun libellePersonne(p: String) = when (p) {
        "eleve" -> "Élève"
        "parent" -> "Parent"
        "personnel" -> "Personnel"
        "visiteur" -> "Visiteur"
        "prestataire" -> "Prestataire"
        "secours" -> "Secours"
        "police" -> "Police ou gendarmerie"
        "inconnu" -> "Personne inconnue"
        else -> p
    }

    fun libelleDestinataire(d: String) = when (d) {
        "" -> "Personne"
        "direction" -> "La direction"
        "cpe" -> "La vie scolaire (CPE)"
        else -> d
    }

    /** Deuxième ligne : personnes par rôle, destinataire, suites. */
    fun detail(f: FaitMainCourante): String = listOfNotNull(
        f.personnes.takeIf { it.isNotEmpty() }?.joinToString(", ") { libellePersonne(it) },
        f.transmisA?.let { "à suivre : ${libelleDestinataire(it)}" },
        if (f.versions.isNotEmpty()) "corrigé" else null,
        if (f.suites.isNotEmpty()) "suite donnée" else null,
    ).joinToString(" · ")
}

// ---------- Appels ----------

suspend fun ApiClient.mainCourante(): MainCouranteJour =
    get("/accueil/main-courante", MainCouranteJour.serializer())

suspend fun ApiClient.noterMainCourante(corps: FaitMainCouranteBody, cle: String? = null): FaitMainCourante =
    post(
        "/accueil/main-courante",
        json.encodeToString(FaitMainCouranteBody.serializer(), corps),
        FaitMainCourante.serializer(),
        cle = cle,
    )

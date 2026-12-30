package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Consignes de santé du jour (socle 34, S2c, SAN-202) : sur le téléphone, l'adulte lit **quoi faire** pour ses élèves, jamais
// pourquoi (catalogue fermé du serveur). Même route que le web : `GET /sante/consignes/du-jour?audience=`. Le serveur décide qui
// lit quelle audience, compte sans les nommer les élèves à fiche protégée et trace chaque lecture. Rien n'est gardé hors ligne
// (`/sante/`).

/** Une consigne en vigueur : seul son libellé est un texte publié. */
@Serializable
data class ConsigneDuJour(val id: String, val libelle: String, val du: String, val au: String? = null)

/** La trousse telle qu'un adulte la voit : lieu et état, sans mot médical. */
@Serializable
data class TrousseDuJour(
    val id: String,
    val lieu: String,
    @SerialName("portee_par_eleve") val porteeParEleve: Boolean = false,
    val etat: String = "",
)

@Serializable
data class EleveAConsignes(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    val consignes: List<ConsigneDuJour> = emptyList(),
    val trousses: List<TrousseDuJour> = emptyList(),
)

@Serializable
data class ConsignesDuJour(
    val audience: String,
    val jour: String,
    val eleves: List<EleveAConsignes> = emptyList(),
    /** Élèves à fiche protégée, comptés seulement. */
    val masques: Int = 0,
)

object ConsignesSante {
    val MODULE = Module("CONSIGNES_SANTE", "Consignes de santé", 221, "valide")

    /** Le personnel qui encadre des élèves (enseignement, repas, sorties, internat, aménagements) ; le serveur juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.enseigne || AUDIENCES.any { a -> a.droits.any { c.a(it) } } || c.a("amenagements.lire"))
    }

    class Audience(val code: String, val libelle: String, val droits: List<String>)

    val AUDIENCES = listOf(
        Audience("professeurs", "Mes élèves", listOf("contraintes.lire")),
        Audience("restauration", "Restauration", listOf("repas.gerer", "repas.scanner")),
        Audience("sorties", "Sorties", listOf("sorties.gerer", "sorties.controler")),
        Audience("internat_nuit", "Internat de nuit", listOf("internat.lire", "internat.appel")),
    )

    const val AESH = "aesh"
    const val LIBELLE_AESH = "Mes accompagnés"
    const val AUCUNE = "Aucune consigne en vigueur aujourd'hui."
    const val REFUS = "Vous n'avez pas accès aux consignes de cette liste."

    /** Listes proposées : celles des droits, puis « Mes accompagnés » pour qui lit les aménagements. */
    fun audiences(droits: List<Droit>, enseigne: Boolean): List<Pair<String, String>> {
        val actions = droits.map { it.action }.toSet()
        val l = AUDIENCES.filter { a -> (a.code == "professeurs" && enseigne) || a.droits.any { it in actions } }
            .map { it.code to it.libelle }
        val aesh = if ("amenagements.lire" in actions || l.isEmpty()) listOf(AESH to LIBELLE_AESH) else emptyList()
        return l + aesh
    }

    fun nom(e: EleveAConsignes): String = listOfNotNull("${e.prenom} ${e.nom}", e.classe).joinToString(" · ")

    fun masques(n: Int): String? = if (n <= 0) null else "$n autre(s) élève(s) : voir l'infirmerie."

    fun trousse(t: TrousseDuJour): String {
        val lieu = if (t.porteeParEleve) "Trousse portée par l'élève" else "Trousse : ${t.lieu}"
        return when (t.etat) {
            "manquante" -> "$lieu (manquante)"
            "sortie" -> "$lieu (sortie)"
            else -> lieu
        }
    }
}

suspend fun ApiClient.consignesDuJour(audience: String): ConsignesDuJour =
    get("/sante/consignes/du-jour?audience=${ApiClient.seg(audience)}", ConsignesDuJour.serializer())

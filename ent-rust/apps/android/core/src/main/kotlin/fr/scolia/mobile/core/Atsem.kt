package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Premier degré : « Ma classe » de l'ATSEM (socle 50, lot L35) ----------
// Sources : `ent-types/src/ecole.rs` (`ClasseAtsemDto`, `EleveAtsemDto`), `ent-api/src/ecole_photos.rs` (`GET /ecoles/atsem/classes`),
// `ent-db/src/ecole_l35.rs`. Le serveur ne donne à l'ATSEM que la liste des élèves (prénom et nom) de la ou des classes où il est
// affecté aujourd'hui : ni appel, ni dossier, ni photo, ni écriture. L'appli n'ajoute aucun droit. Jamais de cache hors ligne.

@Serializable
data class EleveAtsem(val prenom: String, val nom: String)

@Serializable
data class ClasseAtsem(
    @SerialName("classe_id") val classeId: String,
    val libelle: String,
    val eleves: List<EleveAtsem> = emptyList(),
)

object Atsem {
    val MODULE = Module("ATSEM", "Ma classe", 103, "mes_classes")

    /**
     * Le serveur n'expose aucun droit propre à l'ATSEM (la fonction vient de l'équipe de classe, pas d'un droit) : l'écran est
     * proposé au personnel qui n'a pas déjà l'écran « École » (enseignants, direction) ; le serveur juge, une personne non
     * affectée voit « aucune classe ».
     */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && !(c.enseigne || c.a("appel.faire_tout") || c.a("cahier.viser"))
    }

    const val AUCUNE_CLASSE = "Vous n'êtes affecté(e) comme ATSEM à aucune classe aujourd'hui. L'affectation se gère sur le web, auprès de la direction de l'école."
    const val INDISPONIBLE = "Information non disponible."
    const val RAPPEL = "Liste réservée à votre travail en classe : ne la diffusez pas."

    fun resume(c: ClasseAtsem): String = when (val n = c.eleves.size) {
        0 -> "Aucun élève"
        1 -> "1 élève"
        else -> "$n élèves"
    }

    fun nomComplet(e: EleveAtsem) = "${e.prenom} ${e.nom}"

    /** Classes par libellé, élèves par nom puis prénom (le serveur les rend déjà ainsi ; l'ordre est reposé pour ne pas en dépendre). */
    fun ordonnees(l: List<ClasseAtsem>): List<ClasseAtsem> =
        l.sortedBy { it.libelle.lowercase() }.map { c -> c.copy(eleves = c.eleves.sortedWith(compareBy({ it.nom.lowercase() }, { it.prenom.lowercase() }))) }
}

suspend fun ApiClient.classesAtsem(): List<ClasseAtsem> =
    get("/ecoles/atsem/classes", ListSerializer(ClasseAtsem.serializer()))

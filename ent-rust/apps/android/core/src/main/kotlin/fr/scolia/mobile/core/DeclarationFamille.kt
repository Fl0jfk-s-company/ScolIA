package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Socle 11 MB8 : la famille (ou l'élève majeur) prévient d'une absence, présente ou à venir.
// Mécanisme existant : `POST /vs/declarations/famille`. Le serveur décide des droits, du motif et de la période.

@Serializable
data class DeclarationFamilleBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("debut_jour") val debutJour: String,
    @SerialName("fin_jour") val finJour: String,
    val motif: String,
    val commentaire: String? = null,
)

object DeclarationFamille {
    const val COMMENTAIRE_MAX = 1000

    /** `appel` est le motif système « absent à l'appel » : jamais proposé. */
    fun motifsProposes(l: List<MotifAccueil>): List<MotifAccueil> = l.filter { it.code != "appel" }

    /** `null` tant qu'il manque un motif ou que la période est à l'envers. Une fin vide vaut le jour du début. */
    fun corps(eleveId: String, debut: String, fin: String, motif: String, commentaire: String): DeclarationFamilleBody? {
        val d = debut.trim()
        val f = fin.trim().ifEmpty { d }
        if (d.isEmpty() || motif.isBlank() || f < d) return null
        return DeclarationFamilleBody(eleveId, d, f, motif, commentaire.trim().take(COMMENTAIRE_MAX).ifEmpty { null })
    }

    fun intention(b: DeclarationFamilleBody): String = "declarer:${b.eleveId}:${b.debutJour}:${b.finJour}:${b.motif}"
}

suspend fun ApiClient.motifsFamille(): List<MotifAccueil> =
    DeclarationFamille.motifsProposes(get("/motifs-absence", ListSerializer(MotifAccueil.serializer())))

suspend fun ApiClient.declarerAbsenceFamille(corps: DeclarationFamilleBody, cle: String? = null): DeclarationEnregistree =
    post("/vs/declarations/famille", json.encodeToString(DeclarationFamilleBody.serializer(), corps), DeclarationEnregistree.serializer(), cle = cle)

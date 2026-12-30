package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals

class SollicitationsTest {
    @Test
    fun seules_les_propositions_ouvertes_et_les_designations_non_accusees_attendent() {
        fun s(id: String, etat: String, accuse: String? = null) = Sollicitation(id, etat, accuse, message = "m")
        val l = listOf(s("a", "envoyee"), s("b", "designee"), s("c", "designee", "2027-01-01T08:00:00Z"), s("d", "acceptee"), s("e", "expiree"))
        assertEquals(listOf("a", "b"), Sollicitations.aTraiter(l).map { it.id })
    }

    @Test
    fun refus_envoie_un_motif_code() = runTest {
        val serveur = FauxServeur(mapOf("POST /personnels/absences/sollicitations/s1/refuser" to ReponseHttp(200, "{}")))
        ApiClient(FauxServeur.BASE, serveur, { "jeton" }).refuserSollicitation("s1", "delai")
        assertEquals("""{"refus_code":"delai"}""", serveur.recues.single().corps)
    }
}

class QualificationTest {
    @Test
    fun la_qualification_envoie_la_version_lue() = runTest {
        val serveur = FauxServeur(mapOf("POST /assiduite/episodes/e1/qualification" to ReponseHttp(200, "{}")))
        ApiClient(FauxServeur.BASE, serveur, { "jeton" }).qualifierEpisode("e1", QualifierBody("sans_motif", 3))
        assertEquals("""{"qualification":"sans_motif","version":3}""", serveur.recues.single().corps)
    }
}

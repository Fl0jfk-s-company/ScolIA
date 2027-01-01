package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ChangementScolariteTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun le_depot_exige_un_motif_et_un_choix() {
        assertNull(ChangementScolarite.depot("e", "enseignement", "a", null, "  "))
        assertNull(ChangementScolarite.depot("e", "enseignement", null, null, "Envie"))
        val classe = ChangementScolarite.depot("e", "classe", "a", "b", " Envie ")!!
        assertNull(classe.offreAjoutId)
        assertNull(classe.offreRetraitId)
        assertEquals("Envie", classe.motif)
    }

    @Test
    fun deux_demandes_en_attente_au_plus() {
        val d = DemandeChangement("1", "classe", etat = "deposee")
        assertTrue(ChangementScolarite.peutDeposer(listOf(d, d.copy(etat = "refusee"))))
        assertTrue(!ChangementScolarite.peutDeposer(listOf(d, d)))
        assertEquals("Arrêter Latin et suivre Grec", ChangementScolarite.libelleObjet(d.copy(nature = "enseignement", offreRetrait = "Latin", offreAjout = "Grec")))
        assertEquals("Acceptée, à partir du 05/01/2027", ChangementScolarite.libelleEtat(d.copy(etat = "acceptee", effet = "2027-01-05")))
    }

    @Test
    fun l_eleve_et_la_famille_voient_l_ecran() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(ChangementScolarite.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(ChangementScolarite.MODULE))
    }
}

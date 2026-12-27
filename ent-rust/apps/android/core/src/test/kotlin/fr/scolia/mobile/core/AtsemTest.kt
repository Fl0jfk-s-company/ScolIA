package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Premier degré, « Ma classe » de l'ATSEM (socle 50, L35) : visibilité, libellés, lecture, contrat. */
class AtsemTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun ctx(profil: Profil, enseigne: Boolean = false, vararg actions: String) =
        ContexteModule(profil, actions.map { Droit(it, "etablissement") }, enseigne, emptySet())

    @Test
    fun visible_du_personnel_qui_na_pas_lecran_ecole() {
        assertTrue(Atsem.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertFalse(Atsem.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, enseigne = true)))
        assertFalse(Atsem.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, false, "appel.faire_tout")))
        assertFalse(Atsem.DECLARATION.visiblePour(ctx(Profil.FAMILLE)))
        assertFalse(Atsem.DECLARATION.visiblePour(ctx(Profil.ELEVE)))
        assertEquals(103, Atsem.MODULE.ordre)
        // Jamais les deux écrans à la fois.
        for (e in listOf(true, false)) for (a in listOf(emptyArray<String>(), arrayOf("appel.faire_tout"), arrayOf("cahier.viser"))) {
            val c = ctx(Profil.PERSONNEL, e, *a)
            assertFalse(Atsem.DECLARATION.visiblePour(c) && Ecole.DECLARATION.visiblePour(c))
        }
    }

    @Test
    fun resume_et_ordre() {
        val a = ClasseAtsem("c2", "MS B", listOf(EleveAtsem("Léo", "Martin"), EleveAtsem("Nora", "Durand")))
        val b = ClasseAtsem("c1", "GS A", emptyList())
        assertEquals("Aucun élève", Atsem.resume(b))
        assertEquals("2 élèves", Atsem.resume(a))
        assertEquals("1 élève", Atsem.resume(ClasseAtsem("c", "x", listOf(EleveAtsem("A", "B")))))
        val o = Atsem.ordonnees(listOf(a, b))
        assertEquals(listOf("GS A", "MS B"), o.map { it.libelle })
        assertEquals("Nora Durand", Atsem.nomComplet(o[1].eleves[0]))
    }

    @Test
    fun lecture_decodee() = runTest {
        val s = FauxServeur(mapOf("GET /ecoles/atsem/classes" to ReponseHttp(200, """[{"classe_id":"c1","libelle":"PS-MS A","eleves":[{"prenom":"Nora","nom":"Durand"}]}]""")))
        val l = client(s).classesAtsem()
        assertEquals("PS-MS A", l.single().libelle)
        assertEquals("Durand", l.single().eleves.single().nom)
    }

    @Test
    fun contrat_atsem() = runTest {
        ContratModule.verifier("atsem", mapOf("classes" to { c -> c.classesAtsem() }))
    }
}

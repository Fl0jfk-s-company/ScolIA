package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Instances (socle 46, lecture seule) : décodage des fixtures `contrat/mobile/instances/` (écrites sur la forme des réponses de
 * `ent-api/src/instances_dem0.rs`), chemins appelés, règle de visibilité et libellés.
 */
class InstancesTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "instances").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun annee_instances_et_composition_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /instances/annee-courante" to ReponseHttp(200, fixture("annee_courante")),
                "GET /instances?annee=a%201" to ReponseHttp(200, fixture("instances")),
                "GET /instances/i%201/composition?date=2026-12-13" to ReponseHttp(200, fixture("composition")),
            ),
        )
        val c = client(s)
        assertEquals("2026-2027", c.anneeCouranteInstances()?.libelle)
        assertEquals("Conseil d'administration", c.instancesDeLAnnee("a 1").single().libelle)
        val compo = c.compositionInstance("i 1", "2026-12-13")
        assertEquals(1, compo.vacants)
        assertEquals("Composition incomplète : 1 siège(s) vacant(s)", Instances.libelleComposition(compo))
    }

    @Test
    fun aucune_annee_courante_se_decode_en_rien() = runTest {
        val s = FauxServeur(mapOf("GET /instances/annee-courante" to ReponseHttp(200, "null")))
        assertEquals(null, client(s).anneeCouranteInstances())
    }

    @Test
    fun mes_mandats_se_decodent_et_se_libellent() = runTest {
        val s = FauxServeur(mapOf("GET /mandats/mes" to ReponseHttp(200, fixture("mes_mandats"))))
        val m = client(s).mesMandatsInstances().single()
        assertEquals("Titulaire · Élu · depuis le 2026-09-15, jusqu'au 2027-08-31", Instances.libelleMandat(m))
        assertEquals("Fondement à préciser", Instances.libelleFondement("inconnu"))
    }

    @Test
    fun visible_du_personnel_qui_lit_les_instances_seulement() {
        val d = Instances.DECLARATION
        fun ctx(p: Profil, vararg actions: String) =
            ContexteModule(p, actions.map { Droit(it, ContexteModule.PORTEE_ETABLISSEMENT) }, false, emptySet())
        assertTrue(d.visiblePour(ctx(Profil.PERSONNEL, "instances.lire")))
        assertFalse(d.visiblePour(ctx(Profil.PERSONNEL)), "le personnel sans le droit ne voit pas le module")
        assertFalse(d.visiblePour(ctx(Profil.FAMILLE, "instances.lire")))
        assertFalse(d.visiblePour(ctx(Profil.ELEVE, "instances.lire")))
        assertTrue(RegistreModules.declarations.any { it.module == Instances.MODULE })
    }
}

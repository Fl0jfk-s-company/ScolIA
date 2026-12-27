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
    fun mes_elections_et_seances_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /mes-instances/elections" to ReponseHttp(200, fixture("mes_elections")),
                "GET /mes-instances/seances" to ReponseHttp(200, fixture("mes_seances")),
            ),
        )
        val c = client(s)
        val m = c.mesElections().single()
        assertEquals("Résultats proclamés", Instances.libelleEtatElection(m.election.etat))
        assertEquals("Martin Claire", m.elus.single().nom)
        assertEquals("Voyage à Rome : adopté", Instances.libellePoint(c.mesSeances().single().points.single()))
    }

    @Test
    fun mes_instances_est_reservee_aux_familles_et_aux_eleves() {
        fun ctx(p: Profil) = ContexteModule(p, emptyList(), false, emptySet())
        assertTrue(Instances.DECLARATION_MES.visiblePour(ctx(Profil.FAMILLE)))
        assertTrue(Instances.DECLARATION_MES.visiblePour(ctx(Profil.ELEVE)))
        assertFalse(Instances.DECLARATION_MES.visiblePour(ctx(Profil.PERSONNEL)))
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

    @Test
    fun annuaire_accords_et_projets_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /elus/annuaire" to ReponseHttp(200, fixture("annuaire_elus")),
                "GET /elus/mes-accords" to ReponseHttp(200, fixture("mes_accords")),
                "GET /mes-projets-eleves" to ReponseHttp(200, fixture("mes_projets_eleves")),
            ),
        )
        val c = client(s)
        assertEquals("Nadia Petit", c.annuaireElus().elus.single().nom)
        assertEquals(false, c.mesAccordsAssociations().accords.single().accorde)
        assertEquals("Foyer des élèves", c.mesProjetsEleves().projets.single().titre)
    }

    @Test
    fun representants_et_vote_de_seance_se_decodent_et_s_envoient() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /representants" to ReponseHttp(200, fixture("representants")),
                "GET /vote-seance/mes-votes" to ReponseHttp(200, fixture("mes_votes_seance")),
                "POST /representants/fils" to ReponseHttp(201, """{"id":"x"}"""),
                "POST /representants/fils/f%201/reponses" to ReponseHttp(204, ""),
                "POST /vote-seance/scrutins/s%201/voix" to ReponseHttp(204, ""),
            ),
        )
        val c = client(s)
        val e = c.espaceRepresentants()
        assertEquals("Cantine", e.fils.single().sujet)
        assertEquals(null, e.destinations.last().classeId)
        val v = c.mesVotesSeance()
        assertTrue(v.actif)
        assertEquals(1, v.scrutins.single().mesVoix)
        c.ecrireAuxRepresentants(null, "Sujet", "Texte")
        c.repondreAuFil("f 1", "Merci")
        c.voterEnSeance("s 1", "pour")
    }
}

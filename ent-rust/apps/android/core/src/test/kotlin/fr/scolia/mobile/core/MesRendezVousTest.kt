package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mes rendez-vous (socle 19, AG4). */
class MesRendezVousTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun rdv(statut: String, hote: Boolean = false, informe: Boolean = false, debut: String? = null) = RdvIndividuel(
        id = "r1", nature = "scolaire", statut = statut, motifCategorie = "resultats", modalite = "visio", debut = debut,
        jeSuisHote = hote, informeSeulement = informe,
        propositions = if (statut == "propose") listOf(PropositionRdv("p1", "2027-01-12T13:00:00Z", "2027-01-12T13:30:00Z")) else emptyList(),
    )

    @Test
    fun module_pour_tous_les_profils() {
        listOf("parent", "eleve", "prof").forEach {
            assertTrue(Capacites.espacePour(me(it), emptyList()).contient(MesRendezVous.MODULE))
        }
    }

    @Test
    fun boutons_selon_la_place() {
        assertEquals(setOf(ActionRdv.CHOISIR, ActionRdv.ANNULER), MesRendezVous.actions(rdv("propose")))
        assertEquals(setOf(ActionRdv.PROPOSER, ActionRdv.REFUSER), MesRendezVous.actions(rdv("demande", hote = true)))
        assertEquals(setOf(ActionRdv.MARQUER, ActionRdv.ANNULER), MesRendezVous.actions(rdv("confirme", hote = true)))
        assertEquals(setOf(ActionRdv.EMPECHEMENT, ActionRdv.ANNULER), MesRendezVous.actions(rdv("confirme")))
        assertTrue(MesRendezVous.actions(rdv("annule")).isEmpty())
        assertTrue(MesRendezVous.actions(rdv("confirme", informe = true)).isEmpty())
    }

    @Test
    fun horaire_de_paris_cache_pour_un_informe_et_tri() {
        val r = rdv("confirme", debut = "2027-07-12T12:00:00Z")
        assertTrue(MesRendezVous.horaire(r).endsWith("14h00"))
        assertEquals("", MesRendezVous.horaire(r.copy(informeSeulement = true)))
        val tri = MesRendezVous.trier(listOf(rdv("annule"), rdv("confirme"), rdv("demande", hote = true)))
        assertEquals(listOf("demande", "confirme", "annule"), tri.map { it.statut })
    }

    @Test
    fun motif_obligatoire_selon_le_geste() {
        assertNotNull(MesRendezVous.erreurMotif(rdv("confirme", hote = true), ActionRdv.ANNULER, " "))
        assertNull(MesRendezVous.erreurMotif(rdv("confirme"), ActionRdv.ANNULER, ""))
        assertNotNull(MesRendezVous.erreurMotif(rdv("confirme"), ActionRdv.EMPECHEMENT, ""))
    }

    @Test
    fun creneaux_en_heure_de_paris() {
        val ligne = SaisieCreneauRdv("12/01/2027", "14:00", "14h30")
        val c = assertNotNull(MesRendezVous.creneaux(listOf(ligne, SaisieCreneauRdv())))
        assertEquals(listOf(CreneauPropose("2027-01-12T13:00:00Z", "2027-01-12T13:30:00Z")), c.creneaux)
        assertNull(MesRendezVous.creneaux(listOf(SaisieCreneauRdv())))
        assertNull(MesRendezVous.creneaux(listOf(ligne.copy(fin = "13:00"))))
        assertNull(MesRendezVous.creneaux(listOf(ligne, ligne)))
        assertNull(MesRendezVous.demande("e", null, "autre", "", "visio", false, false))
    }

    @Test
    fun appels_et_corps() = runTest {
        val liste = """[{"id":"r1","eleve_id":"e","eleve_nom":"Léa Roy","nature":"scolaire","restreint":false,"hote_user_id":"h","hote_nom":"M. Sol","statut":"propose","initiative":"personnel","motif_categorie":"resultats","motif_detail":null,"modalite":"visio","salle_libelle":null,"lieu_texte":null,"debut":null,"fin":null,"obligatoire":false,"propositions":[{"id":"p1","debut":"2027-01-12T13:00:00Z","fin":"2027-01-12T13:30:00Z"}],"participants":[],"je_suis_hote":false,"informe_seulement":false,"motif_dernier_fait":null}]"""
        val s = FauxServeur(
            mapOf(
                "GET /agenda/rdv" to ReponseHttp(200, liste),
                "GET /agenda/rdv/hotes?eleve_id=e" to ReponseHttp(200, """[{"user_id":"h","nom":"M. Sol","role":"prof"}]"""),
                "POST /agenda/rdv/demandes" to ReponseHttp(200, "{}"),
                "POST /agenda/rdv/r1/choisir" to ReponseHttp(200, "{}"),
                "POST /agenda/rdv/r1/annuler" to ReponseHttp(200, "{}"),
            ),
        )
        assertTrue(MesRendezVous.attendMonChoix(client(s).mesRendezVous().single()))
        assertEquals("M. Sol (professeur)", MesRendezVous.libelleHote(client(s).hotesRdv("e").single()))
        client(s).demanderRdv(MesRendezVous.demande("e", "h", "autre", " ", "visio", false, true)!!, "k1")
        assertEquals("k1", s.recues.last().entetes["Idempotency-Key"])
        assertTrue("motif_detail" !in s.recues.last().corps!!)
        client(s).choisirCreneauRdv("r1", "p1")
        assertEquals("""{"proposition_id":"p1"}""", s.recues.last().corps)
        client(s).annulerRdv("r1", "")
        assertEquals("""{"motif":""}""", s.recues.last().corps)
    }
}

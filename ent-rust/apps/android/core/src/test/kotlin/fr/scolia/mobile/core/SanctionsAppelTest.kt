package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Discipline D11 : exclusion, punition et incident depuis la ligne d'appel. */
class SanctionsAppelTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun les_droits_pilotent_les_boutons_sans_ouvrir_de_module() {
        val e = Capacites.espacePour(me("prof"), listOf(Droit("punitions.donner", "mes_classes")))
        assertTrue(e.punit)
        assertFalse(e.incident)
        val f = Capacites.espacePour(me("vie_scolaire"), listOf(Droit("incidents.declarer", "etablissement")))
        assertTrue(f.incident)
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("punitions.donner", "etablissement"))).punit)
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).punit)
    }

    @Test
    fun exclusion_exige_motif_travail_et_accompagnement_connu() {
        assertNull(SanctionsAppel.exclusion("e", " ", "exos", "seul"))
        assertNull(SanctionsAppel.exclusion("e", "Perturbation", "", "seul"))
        assertNull(SanctionsAppel.exclusion("e", "Perturbation", "exos", "en_voiture"))
        assertNull(SanctionsAppel.exclusion("e", "x".repeat(501), "exos", "seul"))
        val b = SanctionsAppel.exclusion("e", " Perturbation ", " exos ", "delegue")!!
        assertEquals("Perturbation", b.motifFamille)
        assertEquals("exos", b.travail)
    }

    @Test
    fun punition_exige_un_type_et_un_motif_famille() {
        assertNull(SanctionsAppel.punition(null, "e", "Motif", "", null))
        assertNull(SanctionsAppel.punition("t", "e", "", "", null))
        assertNull(SanctionsAppel.punition("t", "e", "Motif", "", 0))
        val b = SanctionsAppel.punition("t", "e", "Motif", "  ", 60)!!
        assertNull(b.travail, "un travail vide n'est pas envoyé")
        assertEquals(60, b.dureeMinutes)
        assertEquals(listOf("e"), b.eleves.map { it.eleveId })
    }

    @Test
    fun incident_a_l_instant_dans_la_salle_avec_l_eleve_et_son_role() {
        assertNull(SanctionsAppel.incident("e", "inconnu", "ordinaire", "faits"))
        assertNull(SanctionsAppel.incident("e", "victime", "grave", "faits"))
        assertNull(SanctionsAppel.incident("e", "victime", "ordinaire", " "))
        val b = SanctionsAppel.incident("e", "victime", "immediate", " faits ", Instant.parse("2027-03-08T09:30:12.987Z"))!!
        assertEquals("2027-03-08T09:30:12Z", b.survenuLe)
        assertEquals("minute", b.precision)
        assertEquals("salle", b.lieuType)
        assertEquals("faits", b.faitsInternes)
        assertEquals(listOf(PersonneIncident("e", "victime")), b.personnes)
        assertTrue(SanctionsAppel.infoIncident(IncidentDeclare("i", "INC-1", "declare", "immediate")).contains("direction"))
    }

    @Test
    fun types_actifs_par_ordre() {
        val l = SanctionsAppel.types(listOf(TypePunition("1", "retenue", "Retenue", null, true, 2), TypePunition("2", "devoir", "Devoir", null, false, 0), TypePunition("3", "excuse", "Excuse", null, true, 1)))
        assertEquals(listOf("3", "1"), l.map { it.id })
    }

    @Test
    fun exclusion_hors_liste_travail_obligatoire_et_heure_figee() {
        val l = SanctionsAppel.types(listOf(TypePunition("1", "retenue", "Retenue", null, true, 2), TypePunition("2", "exclusion_cours", "Exclusion", null, true, 1)))
        assertEquals(listOf("1"), l.map { it.id })
        assertTrue(SanctionsAppel.travailObligatoire(TypePunition("3", "devoir_supplementaire", "Devoir")))
        assertFalse(SanctionsAppel.travailObligatoire(TypePunition("1", "retenue", "Retenue")))
        assertNull(SanctionsAppel.punition("t", "e", "Motif", " ", null, travailObligatoire = true))
        assertNotNull(SanctionsAppel.punition("t", "e", "Motif", "Exercices", null, travailObligatoire = true))
        val t0 = java.time.Instant.parse("2026-12-21T09:15:30Z")
        val a = SanctionsAppel.incident("e", "auteur_presume", "ordinaire", "Faits", t0)!!
        val b = SanctionsAppel.incident("e", "auteur_presume", "ordinaire", "Faits", t0)!!
        assertEquals(SanctionsAppel.intentionIncident(a), SanctionsAppel.intentionIncident(b))
        assertNotEquals(SanctionsAppel.intentionIncident(a), SanctionsAppel.intentionIncident(SanctionsAppel.incident("e", "auteur_presume", "ordinaire", "Faits", t0.plusSeconds(60))!!))
    }

    @Test
    fun les_ecritures_envoient_les_bons_chemins_et_une_cle() = runTest {
        val punition = """{"id":"p1","numero":"PUN-1","eleve_id":"e1","fait_constate":false,"etat":"donnee","alertes_motif_interne":[]}"""
        val incident = """{"id":"i1","numero":"INC-1","etat":"declare","gravite":"ordinaire","fait_constate":true,"engagement_obligatoire":false,"alertes_texte_interne":[]}"""
        val s = FauxServeur(
            mapOf(
                "POST /appels/a1/discipline/exclusion" to ReponseHttp(201, punition),
                "POST /discipline/punitions" to ReponseHttp(201, "[$punition]"),
                "POST /discipline/incidents" to ReponseHttp(201, incident),
            ),
        )
        val c = client(s)
        c.exclureDuCours("a1", SanctionsAppel.exclusion("e1", "Perturbation", "exos", "seul")!!, "k1")
        c.donnerPunition(SanctionsAppel.punition("t1", "e1", "Motif", "", null)!!, "k2")
        c.declarerIncident(SanctionsAppel.incident("e1", "auteur_presume", "ordinaire", "faits")!!, "k3")
        assertEquals(listOf("k1", "k2", "k3"), s.recues.map { it.entetes["Idempotency-Key"] })
        assertTrue(s.recues[0].corps!!.contains("\"accompagne_par\":\"seul\""))
        assertFalse(s.recues[1].corps!!.contains("\"travail\""), "pas de travail vide")
        assertTrue(s.recues[2].corps!!.contains("\"precision\":\"minute\"") && s.recues[2].corps!!.contains("\"role\":\"auteur_presume\""))
        assertNotEquals(SanctionsAppel.intentionPunition(SanctionsAppel.punition("t1", "e1", "A", "", null)!!), SanctionsAppel.intentionPunition(SanctionsAppel.punition("t1", "e1", "B", "", null)!!))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "sanctions_appel",
            mapOf(
                "types" to { c -> c.typesPunition() },
                "exclure" to { c -> c.exclureDuCours("00000000-0000-0000-0000-0000000000a1", SanctionsAppel.exclusion("00000000-0000-0000-0000-000000000003", "Perturbation répétée", "Exercices 4 à 6", "delegue")!!) },
                "punir" to { c -> c.donnerPunition(SanctionsAppel.punition("00000000-0000-0000-0000-000000000001", "00000000-0000-0000-0000-000000000003", "Bavardages", "", 60)!!) },
                "incident" to { c -> c.declarerIncident(SanctionsAppel.incident("00000000-0000-0000-0000-000000000003", "auteur_presume", "ordinaire", "Dispute en classe")!!) },
            ),
        )
    }
}

package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Discipline D11 : appel de retenue et exclus de cours. */
class RetenuesAedTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun s(id: String, jour: String, debut: String, etat: String = "planifiee") = SeanceRetenue(id, jour, debut, "19:00:00", null, 10, 2, etat)
    private fun x(id: String, exclu: String, arrivee: String? = null) = ExclusionCours(id, "N$id", "e$id", "Léa Martin", null, exclu, "seul", arrivee)

    @Test
    fun modules_pour_qui_a_les_droits() {
        assertTrue(Capacites.espacePour(me("vie_scolaire"), listOf(Droit("discipline.retenues.gerer", "etablissement"))).contient(RetenuesAed.MODULE))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("punitions.donner", "mes_classes"))).contient(RetenuesAed.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(RetenuesAed.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(RetenuesAed.MODULE))
        assertTrue(Capacites.espacePour(me("vie_scolaire"), listOf(Droit("localisation.poser", "etablissement"))).contient(ExclusionsCours.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("punitions.donner", "mes_classes"))).contient(ExclusionsCours.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(ExclusionsCours.MODULE))
    }

    @Test
    fun seances_chronologiques_les_annulees_en_dernier() {
        val l = RetenuesAed.ordonner(listOf(s("1", "2027-03-09", "17:00:00"), s("2", "2027-03-08", "17:30:00", "annulee"), s("3", "2027-03-08", "16:00:00"), s("4", "2027-03-08", "12:00:00", "tenue")))
        assertEquals(listOf("4", "3", "1", "2"), l.map { it.id })
        assertTrue(RetenuesAed.pointable(l[1]))
        assertFalse(RetenuesAed.pointable(l[0]))
        assertEquals("17:00", RetenuesAed.hm("17:00:00"))
    }

    @Test
    fun corps_de_pointage_n_envoie_que_les_choix_valides_et_le_travail_des_presents() {
        assertNull(RetenuesAed.corps(emptyMap(), emptyMap()))
        assertNull(RetenuesAed.corps(mapOf("a" to "inconnu"), emptyMap()))
        val b = RetenuesAed.corps(mapOf("b" to "absent", "a" to "present", "c" to "retard"), mapOf("a" to true, "b" to true))!!
        assertEquals(listOf("a", "b", "c"), b.lignes.map { it.punitionId })
        assertEquals(true, b.lignes[0].travailRendu)
        assertNull(b.lignes[1].travailRendu, "un absent n'a pas de travail rendu")
        assertNull(b.lignes[2].travailRendu)
        assertTrue(RetenuesAed.intentionPointer("s", b) != RetenuesAed.intentionPointer("s", RetenuesAed.corps(mapOf("a" to "absent"), emptyMap())!!))
    }

    @Test
    fun un_eleve_deja_pointe_n_a_plus_de_choix_et_la_cloture_exige_tout_pointe() {
        fun ligne(id: String, presence: String?) = LigneRetenue("a$id", "p$id", "e$id", "Léa Martin", presence = presence)
        val libre = ListeRetenue(s("1", "2026-12-21", "17:00:00"), listOf(ligne("1", "present"), ligne("2", null)))
        assertFalse(RetenuesAed.choisissable(libre.lignes[0]))
        assertTrue(RetenuesAed.choisissable(libre.lignes[1]))
        assertFalse(RetenuesAed.peutClore(libre))
        assertTrue(RetenuesAed.peutClore(libre.copy(lignes = listOf(ligne("1", "present"), ligne("2", "absent")))))
    }

    @Test
    fun pointer_envoie_les_lignes_avec_une_cle_et_clore_un_corps_json() = runTest {
        val s = FauxServeur(mapOf("POST /discipline/retenues/seances/s1/pointer" to ReponseHttp(200, """{"pointees":1}"""), "POST /discipline/retenues/seances/s1/clore" to ReponseHttp(204, "")))
        client(s).pointerRetenue("s1", PointerRetenueBody(listOf(PointageRetenue("p1", "present", true))), "k1")
        client(s).clorePointageRetenue("s1", "k2")
        assertEquals("k1", s.recues[0].entetes["Idempotency-Key"])
        assertTrue(s.recues[0].corps!!.contains("\"punition_id\":\"p1\"") && s.recues[0].corps!!.contains("\"travail_rendu\":true"))
        assertEquals("k2", s.recues[1].entetes["Idempotency-Key"])
        assertEquals("{}", s.recues[1].corps)
    }

    @Test
    fun exclus_pas_encore_arrives_en_premier() {
        val l = ExclusionsCours.ordonner(listOf(x("1", "2027-03-08T08:00:00Z", "2027-03-08T08:05:00Z"), x("2", "2027-03-08T10:00:00Z"), x("3", "2027-03-08T09:00:00Z")))
        assertEquals(listOf("3", "2", "1"), l.map { it.punitionId })
        assertEquals(2, ExclusionsCours.enAttente(l))
        assertEquals("2 élèves exclus ne sont pas encore arrivés.", ExclusionsCours.resume(l))
        assertEquals("Aucun élève exclu de cours aujourd'hui.", ExclusionsCours.resume(emptyList()))
        assertEquals("Tous les élèves exclus sont arrivés.", ExclusionsCours.resume(listOf(l[2])))
    }

    @Test
    fun arrivee_envoie_un_corps_json_avec_une_cle() = runTest {
        val s = FauxServeur(mapOf("POST /discipline/exclusions/p1/arrivee" to ReponseHttp(204, "")))
        client(s).confirmerArriveeExclusion("p1", "k1")
        assertEquals("k1", s.recues.single().entetes["Idempotency-Key"])
        assertEquals("{}", s.recues.single().corps)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "retenues_aed",
            mapOf(
                "seances" to { c -> c.seancesRetenue("2027-03-08", "2027-03-14") },
                "liste" to { c -> c.listeRetenue("00000000-0000-0000-0000-000000000001") },
            ),
        )
        ContratModule.verifier("exclusions_cours", mapOf("exclusions" to { c -> c.exclusionsDuJour("2027-03-08") }))
    }

    private fun liste(etat: String, vararg l: Pair<String, String?>) =
        ListeRetenue(s("s1", "2027-03-08", "16:00:00", etat), l.map { LigneRetenue("a${it.first}", it.first, "e", "N", presence = it.second) })

    @Test
    fun pointage_hors_ligne_envoie_seulement_ce_qui_manque() = runTest {
        val j = JournalRetenue()
        j.noter("s1", PointerRetenueBody(listOf(PointageRetenue("p1", "present"), PointageRetenue("p2", "absent"), PointageRetenue("p3", "present"), PointageRetenue("p4", "present"))))
        val relu = JournalRetenue().apply { importer(j.exporter()) }
        assertEquals(4, relu.nbEnAttente())
        var envoye: PointerRetenueBody? = null
        val b = relu.envoyer("s1", { liste("planifiee", "p1" to null, "p2" to "absent", "p3" to "excuse") }) { _, c -> envoye = c }
        assertEquals(listOf("p1"), envoye!!.lignes.map { it.punitionId })
        assertEquals(BilanRetenue(1, 1, 1), b)
        assertEquals(0, relu.nbEnAttente())
    }

    @Test
    fun pointage_hors_ligne_garde_le_journal_si_l_envoi_echoue() = runTest {
        val j = JournalRetenue()
        j.noter("s1", PointerRetenueBody(listOf(PointageRetenue("p1", "present"))))
        runCatching { j.envoyer("s1", { liste("planifiee", "p1" to null) }) { _, _ -> throw ErreurApi.HorsLigne(null) } }
        assertEquals(1, j.nbEnAttente())
    }

    @Test
    fun exclusion_non_transmise() {
        assertTrue(ExclusionRepli.nonTransmise(ErreurApi.HorsLigne(null)))
        assertTrue(ExclusionRepli.nonTransmise(ErreurApi.Serveur(503)))
        assertFalse(ExclusionRepli.nonTransmise(ErreurApi.NonAuthentifie("x")))
    }
}

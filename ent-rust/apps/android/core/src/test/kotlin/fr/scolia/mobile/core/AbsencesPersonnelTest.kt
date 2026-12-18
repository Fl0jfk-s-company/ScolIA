package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mes absences (absences du personnel, socle 15, A12) : écran de l'agent, règles lues du serveur. */
class AbsencesPersonnelTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val natures = listOf(
        NatureAbsence("maladie", "Maladie", "sante", texteLibrePermis = false),
        NatureAbsence("formation", "Formation", "service", texteLibrePermis = true),
    )

    private fun absence(etat: String = "declaree", debut: String = "2026-12-06T23:00:00Z", fin: String = "2026-12-07T23:00:00Z") =
        AbsencePersonnel(id = "a1", agentId = "g1", etat = etat, debut = debut, fin = fin)

    @Test
    fun module_pour_tout_le_personnel_et_pour_lui_seul() {
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes")))
        assertTrue(prof.contient(AbsencesPersonnel.MODULE_MES_ABSENCES))
        assertEquals(Module.PROFIL, prof.modules.last(), "« Mon compte » reste en dernier")
        assertTrue(Capacites.espacePour(me("secretaire"), emptyList()).contient(AbsencesPersonnel.MODULE_MES_ABSENCES))
        // Élève et famille : jamais (le serveur refuserait : 403).
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(AbsencesPersonnel.MODULE_MES_ABSENCES))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(AbsencesPersonnel.MODULE_MES_ABSENCES))
        // Passkey à enrôler : uniquement l'enrôlement.
        val enrol = Capacites.espacePour(Me("u", "x@y.fr", "e", "prof", null, 1, "enrolement", "mdp", "mobile", false), emptyList())
        assertFalse(enrol.contient(AbsencesPersonnel.MODULE_MES_ABSENCES))
    }

    @Test
    fun lecture_des_jours_et_des_heures_saisis() {
        assertEquals("2026-12-05", AbsencesPersonnel.jourDepuisSaisie("05/12/2026"))
        assertEquals("2026-12-05", AbsencesPersonnel.jourDepuisSaisie(" 5/12/2026 "))
        assertNull(AbsencesPersonnel.jourDepuisSaisie("31/02/2026"), "jour inexistant")
        assertNull(AbsencesPersonnel.jourDepuisSaisie("5/12/26"), "année sur quatre chiffres")
        assertNull(AbsencesPersonnel.jourDepuisSaisie("2026-12-05"))
        assertNull(AbsencesPersonnel.jourDepuisSaisie("a/b/cdef"))
        assertEquals("08:30:00", AbsencesPersonnel.heureDepuisSaisie("8:30"))
        assertEquals("08:30:00", AbsencesPersonnel.heureDepuisSaisie("08h30"))
        assertNull(AbsencesPersonnel.heureDepuisSaisie("25:00"))
        assertNull(AbsencesPersonnel.heureDepuisSaisie("8"))
    }

    @Test
    fun memes_refus_que_le_serveur_avant_l_envoi() {
        fun e(s: AbsencesPersonnel.Saisie) = AbsencesPersonnel.erreur(s, natures)
        assertNull(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026")))
        assertTrue(e(AbsencesPersonnel.Saisie("", "05/12/2026"))!!.contains("Premier jour"))
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "x"))!!.contains("Dernier jour"))
        assertTrue(e(AbsencesPersonnel.Saisie("06/12/2026", "05/12/2026"))!!.contains("précéder"))
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", heureDebut = "08:00"))!!.contains("deux heures"))
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", "12:00", "08:00"))!!.contains("suivre"))
        assertNull(e(AbsencesPersonnel.Saisie("05/12/2026", "06/12/2026", "12:00", "08:00")), "jours différents : l'ordre des heures est libre")
        // Texte libre : seulement si la nature le permet, 200 caractères Unicode au plus.
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", natureCode = "maladie", texteLibre = "grippe")) != null)
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", texteLibre = "stage")) != null, "sans nature : refusé")
        assertNull(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", natureCode = "formation", texteLibre = "🎓".repeat(200))))
        assertTrue(e(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", natureCode = "formation", texteLibre = "🎓".repeat(201))) != null)
    }

    @Test
    fun corps_envoye_seulement_ce_que_l_agent_a_dit() {
        val c = AbsencesPersonnel.corps(AbsencesPersonnel.Saisie("5/12/2026", "07/12/2026", natureCode = "formation", texteLibre = " stage\tCPE ", finProvisoire = true))
        assertEquals(DeclarerAbsenceBody("formation", "2026-12-05", "2026-12-07", null, null, "stage CPE", true), c)
        val json = Json { explicitNulls = false; encodeDefaults = true }
        val o = json.parseToJsonElement(json.encodeToString(DeclarerAbsenceBody.serializer(), c)).jsonObject
        assertEquals(setOf("nature_code", "debut", "fin", "texte_libre", "fin_provisoire"), o.keys, "pas d'heures ni d'agent : journée entière, soi-même")
        // « Je préciserai plus tard » : aucune nature envoyée.
        val sans = AbsencesPersonnel.corps(AbsencesPersonnel.Saisie("05/12/2026", "05/12/2026", "08:30", "12:00"))
        assertNull(sans.natureCode)
        assertEquals("08:30:00", sans.heureDebut)
        assertEquals("12:00:00", sans.heureFin)
        assertEquals(AbsencesPersonnel.intention(sans), AbsencesPersonnel.intention(AbsencesPersonnel.corps(AbsencesPersonnel.Saisie("5/12/2026", "5/12/2026", "8:30", "12:00"))))
        assertNotEquals(AbsencesPersonnel.intention(sans), AbsencesPersonnel.intention(c))
    }

    @Test
    fun periode_en_jour_de_l_etablissement_fin_exclusive() {
        // Journée entière du 7 décembre (Paris, hiver : UTC+1) : fin exclusive = minuit du 8.
        assertEquals("Le 07/12/2026", AbsencesPersonnel.periode(absence()))
        assertEquals("Du 05/12/2026 au 07/12/2026", AbsencesPersonnel.periode(absence(debut = "2026-12-04T23:00:00Z")))
        assertEquals("Le 07/12/2026, de 08:30 à 12:00", AbsencesPersonnel.periode(absence(debut = "2026-12-07T07:30:00Z", fin = "2026-12-07T11:00:00Z")))
        assertEquals("Le 07/12/2026 (fin provisoire)", AbsencesPersonnel.periode(absence().copy(finProvisoire = true)))
        assertEquals("07/12/2026", AbsencesPersonnel.dernierJourSaisie(absence()))
        // Heure d'été : minuit de Paris = 22:00 UTC la veille.
        assertEquals("Le 15/07/2027", AbsencesPersonnel.periode(absence(debut = "2027-07-14T22:00:00Z", fin = "2027-07-15T22:00:00Z")))
        assertEquals("Dates inconnues", AbsencesPersonnel.periode(absence(debut = "n'importe quoi")))
    }

    @Test
    fun gestes_proposes_selon_l_etat_et_l_heure() {
        val avant = Instant.parse("2026-12-01T10:00:00Z")
        val pendant = Instant.parse("2026-12-07T10:00:00Z")
        val apres = Instant.parse("2026-12-20T10:00:00Z")
        assertTrue(AbsencesPersonnel.peutAnnuler(absence(), avant), "avant son début")
        assertFalse(AbsencesPersonnel.peutAnnuler(absence(), pendant), "commencée : le serveur refuse (403), la direction décide")
        assertFalse(AbsencesPersonnel.peutAnnuler(absence("annulee"), avant))
        assertTrue(AbsencesPersonnel.peutChangerFin(absence("validee"), pendant))
        assertFalse(AbsencesPersonnel.peutChangerFin(absence("validee"), apres), "terminée")
        assertFalse(AbsencesPersonnel.peutChangerFin(absence("refusee"), pendant))
        assertTrue(AbsencesPersonnel.peutConfirmer(absence("signalee")))
        assertFalse(AbsencesPersonnel.peutConfirmer(absence("declaree")))
        assertTrue(AbsencesPersonnel.estAVenir(absence(), pendant))
        assertFalse(AbsencesPersonnel.estAVenir(absence(), apres))
        assertFalse(AbsencesPersonnel.estAVenir(absence("annulee"), avant))
        assertEquals("Validée", AbsencesPersonnel.libelleEtat("validee"))
        assertEquals("État inconnu", AbsencesPersonnel.libelleEtat("zzz"))
    }

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)", nouvelleCle = { "cle-1" })

    private val absenceJson = """{"id":"a1","agent_id":"g1","etat":"declaree","debut":"2026-12-06T23:00:00Z","fin":"2026-12-07T23:00:00Z",
        "fin_provisoire":false,"nature_code":"maladie","nature_libelle":"Maladie","decision":"interne","confirmee_par":"agent","circuit":[],"cle_inconnue":1}"""

    @Test
    fun declarer_porte_une_cle_d_idempotence_et_lit_les_chevauchements() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /personnels/absences" to ReponseHttp(201, """{"absences":[$absenceJson],"chevauchements":["b2"]}"""),
            ),
        )
        val d = client(s).declarerAbsence(AbsencesPersonnel.corps(AbsencesPersonnel.Saisie("07/12/2026", "07/12/2026", natureCode = "maladie")))
        assertEquals("Maladie", d.absences.single().natureLibelle)
        assertEquals(listOf("b2"), d.chevauchements)
        assertEquals("cle-1", s.recues.single().entetes["Idempotency-Key"])
    }

    @Test
    fun lectures_et_gestes_appellent_les_bonnes_routes() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /personnels/absences/natures" to ReponseHttp(200, """[{"code":"maladie","libelle":"Maladie","famille":"sante","texte_libre_permis":false,"piece_attendue":"arret"}]"""),
                "GET /personnels/absences/moi" to ReponseHttp(200, "[$absenceJson]"),
                "POST /personnels/absences/a1/annuler" to ReponseHttp(200, absenceJson),
                "POST /personnels/absences/a1/prolonger" to ReponseHttp(200, absenceJson),
                "POST /personnels/absences/a1/ecourter" to ReponseHttp(200, absenceJson),
                "POST /personnels/absences/a1/confirmer" to ReponseHttp(200, absenceJson),
            ),
        )
        val c = client(s)
        assertEquals("maladie", c.naturesAbsence().single().code)
        assertEquals("a1", c.mesAbsencesPersonnel().single().id)
        c.annulerAbsence("a1")
        c.prolongerAbsence("a1", AbsencesPersonnel.corpsFin("09/12/2026")!!)
        c.ecourterAbsence("a1", ChangerFinAbsenceBody("2026-12-06"))
        c.confirmerAbsence("a1", ConfirmerAbsenceBody("maladie"))
        val envoyees = s.recues.map { it.methode + " " + it.url.substringAfter(FauxServeur.BASE.trimEnd('/')) }
        assertEquals(
            listOf(
                "GET /personnels/absences/natures", "GET /personnels/absences/moi", "POST /personnels/absences/a1/annuler",
                "POST /personnels/absences/a1/prolonger", "POST /personnels/absences/a1/ecourter", "POST /personnels/absences/a1/confirmer",
            ),
            envoyees,
        )
        assertEquals("{}", s.recues[2].corps, "annuler : corps vide mais JSON")
        assertTrue(s.recues[3].corps!!.contains("\"fin\":\"2026-12-09\""))
        assertNull(AbsencesPersonnel.corpsFin("n'importe quoi"))
    }

    // ---------- Absences de l'équipe ----------

    @Test
    fun module_equipe_pour_les_valideurs_et_l_organisation_seulement() {
        fun e(vararg d: String) = Capacites.espacePour(me("direction"), d.map { Droit(it, "etablissement") })
        assertFalse(e().contient(AbsencesPersonnel.MODULE_EQUIPE))
        assertTrue(e("personnels.absences.valider").contient(AbsencesPersonnel.MODULE_EQUIPE))
        assertTrue(e("personnels.absences.lire_organisation").contient(AbsencesPersonnel.MODULE_EQUIPE))
        assertFalse(e("absences.lire").contient(AbsencesPersonnel.MODULE_EQUIPE))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("personnels.absences.valider", "etablissement"))).contient(AbsencesPersonnel.MODULE_EQUIPE))
        assertTrue(e("personnels.absences.valider").contient(AbsencesPersonnel.MODULE_MES_ABSENCES), "le valideur déclare aussi la sienne")
    }

    @Test
    fun jours_de_l_equipe_en_heure_de_paris() {
        // 23:30 UTC le 6 décembre = 00:30 à Paris le 7.
        assertEquals("2026-12-07", AbsencesPersonnel.aujourdhui(Instant.parse("2026-12-06T23:30:00Z")))
        assertEquals("2026-12-08", AbsencesPersonnel.jourDecale("2026-12-07", 1))
        assertEquals("2026-11-30", AbsencesPersonnel.jourDecale("2026-12-01", -1))
        assertNull(AbsencesPersonnel.jourDecale("zzz", 1))
        assertEquals("lundi 07/12/2026", AbsencesPersonnel.jourLisible("2026-12-07"))
        val a = AbsenceOrganisation("a1", "g1", "Severus Rogue", "2026-12-06T23:00:00Z", "2026-12-07T23:00:00Z", true)
        assertEquals("Severus Rogue · Le 07/12/2026", AbsencesPersonnel.ligneEquipe(a))
        assertEquals("Severus Rogue · Le 07/12/2026 · à confirmer", AbsencesPersonnel.ligneEquipe(a.copy(confirmee = false)))
        assertEquals("Un agent · Le 07/12/2026", AbsencesPersonnel.ligneEquipe(a.copy(agentLabel = null)))
    }

    @Test
    fun decision_du_valideur_seulement_sur_une_absence_en_attente() {
        assertTrue(AbsencesPersonnel.peutDecider(absence("declaree")))
        assertTrue(AbsencesPersonnel.peutDecider(absence("en_instruction")))
        assertFalse(AbsencesPersonnel.peutDecider(absence("validee")))
        assertFalse(AbsencesPersonnel.peutDecider(absence("signalee")), "non confirmée : rien à décider")
        assertNull(AbsencesPersonnel.erreurNote("x".repeat(1000)))
        assertTrue(AbsencesPersonnel.erreurNote("x".repeat(1001)) != null)
        assertNull(AbsencesPersonnel.noteOuNull("  \t "))
        assertEquals("pas conforme", AbsencesPersonnel.noteOuNull(" pas\tconforme "))
        assertNotEquals(AbsencesPersonnel.intentionDecision("valider", "a1"), AbsencesPersonnel.intentionDecision("refuser", "a1"))
        assertNotEquals(AbsencesPersonnel.intentionDecision("refuser", "a1", "x"), AbsencesPersonnel.intentionDecision("refuser", "a1", "y"))
    }

    @Test
    fun equipe_appelle_les_bonnes_routes() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /personnels/absences/organisation?du=2026-12-07&au=2026-12-07" to ReponseHttp(
                    200,
                    """[{"id":"a1","agent_id":"g1","agent_label":"Severus Rogue","debut":"2026-12-06T23:00:00Z","fin":"2026-12-07T23:00:00Z","confirmee":false}]""",
                ),
                "GET /personnels/absences/a-valider" to ReponseHttp(200, "[$absenceJson]"),
                "POST /personnels/absences/a1/valider" to ReponseHttp(200, absenceJson),
                "POST /personnels/absences/a1/refuser" to ReponseHttp(200, absenceJson),
            ),
        )
        val c = client(s)
        assertFalse(c.absencesEquipe("2026-12-07", "2026-12-07").single().confirmee)
        assertEquals("a1", c.absencesAValider().single().id)
        c.validerAbsence("a1")
        c.refuserAbsence("a1", "dossier incomplet")
        assertEquals("{}", s.recues[2].corps, "valider : corps vide mais JSON")
        assertTrue(s.recues[3].corps!!.contains("\"note\":\"dossier incomplet\""))
        assertEquals("cle-1", s.recues[2].entetes["Idempotency-Key"])
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier(
            "absences_personnel",
            mapOf(
                "natures" to { c -> c.naturesAbsence() },
                "declarer" to { c -> c.declarerAbsence(AbsencesPersonnel.corps(AbsencesPersonnel.Saisie("20/09/2027", "21/09/2027"))) },
                "moi" to { c -> c.mesAbsencesPersonnel() },
                "prolonger" to { c -> c.prolongerAbsence("a1", ChangerFinAbsenceBody("2027-09-23")) },
                "ecourter" to { c -> c.ecourterAbsence("a1", ChangerFinAbsenceBody("2027-09-22")) },
                "confirmer" to { c -> c.confirmerAbsence("a1") },
                "annuler" to { c -> c.annulerAbsence("a1") },
                "organisation" to { c -> c.absencesEquipe("2027-09-20", "2027-09-22") },
                "a_valider" to { c -> c.absencesAValider() },
                "valider" to { c -> c.validerAbsence("a1") },
                "refuser" to { c -> c.refuserAbsence("a1", "Dossier incomplet") },
            ),
        )
    }
}

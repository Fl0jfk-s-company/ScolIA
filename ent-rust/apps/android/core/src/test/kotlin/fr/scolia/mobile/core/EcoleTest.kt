package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Premier degré (socle 50, E50-8) : JSON tel que le serveur le sérialise, requêtes envoyées, logique d'écran. */
class EcoleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private val fr = { j: String -> j.split('-').reversed().joinToString("/") }

    private val eleves = listOf(
        EleveClasseEcole("e2", "Martin", "Zoé"),
        EleveClasseEcole("e1", "Durand", "Léo"),
        EleveClasseEcole("e3", "Durand", "Alice"),
    )

    @Test
    fun le_module_n_est_propose_qu_au_personnel_qui_enseigne_ou_dirige() {
        fun ctx(p: Profil, droits: List<Droit> = emptyList(), enseigne: Boolean = false) = ContexteModule(p, droits, enseigne, emptySet())
        assertTrue(Ecole.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, enseigne = true)))
        assertTrue(Ecole.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, listOf(Droit("appel.faire_tout", "etablissement")))))
        assertTrue(Ecole.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, listOf(Droit("cahier.viser", "etablissement")))))
        assertFalse(Ecole.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertFalse(Ecole.DECLARATION.visiblePour(ctx(Profil.FAMILLE, enseigne = true)))
        assertFalse(Ecole.DECLARATION.visiblePour(ctx(Profil.ELEVE, enseigne = true)))
    }

    @Test
    fun les_classes_du_premier_degre_sont_reconnues_sinon_toutes_restent() {
        assertEquals(true, Ecole.niveauPremierDegre("CE1"))
        assertEquals(true, Ecole.niveauPremierDegre("ce1-ce2"))
        assertEquals(true, Ecole.niveauPremierDegre("CM2"))
        assertEquals(false, Ecole.niveauPremierDegre("4EME"))
        assertNull(Ecole.niveauPremierDegre(null))
        val ecole = ClasseEcole("c1", "a", "CE1-A", "CE1 A", "CE1")
        val college = ClasseEcole("c2", "a", "4B", "4B", "4EME")
        val inconnue = ClasseEcole("c3", "a", "X", "", null)
        assertEquals(listOf("c1", "c3"), Ecole.classesAffichees(listOf(ecole, college, inconnue)).map { it.id })
        assertEquals(listOf("c2"), Ecole.classesAffichees(listOf(college)).map { it.id }, "aucune classe d'école reconnue : le serveur tranchera")
        assertEquals("CE1 A", Ecole.titreClasse(ecole))
        assertEquals("X", Ecole.titreClasse(inconnue))
    }

    @Test
    fun les_eleves_sont_tries_par_nom_puis_prenom_et_limites_aux_attendus() {
        assertEquals(listOf("e3", "e1", "e2"), Ecole.elevesTries(eleves).map { it.id })
        assertEquals(listOf("e1", "e2"), Ecole.elevesTries(eleves, listOf("e2", "e1")).map { it.id })
        // Un attendu absent de la liste de la classe reste affiché.
        val avecInconnu = Ecole.elevesTries(eleves, listOf("e1", "x"))
        assertEquals(listOf("x", "e1"), avecInconnu.map { it.id })
        assertEquals("Élève", avecInconnu.first().prenom)
        assertEquals("Zoé Martin", Ecole.nomEleve(eleves, "e2"))
        assertEquals("Élève", Ecole.nomEleve(eleves, "inconnu"))
    }

    @Test
    fun la_demi_journee_par_defaut_suit_l_heure() {
        assertEquals("matin", Ecole.demiJourneeParDefaut(8))
        assertEquals("matin", Ecole.demiJourneeParDefaut(11))
        assertEquals("apres_midi", Ecole.demiJourneeParDefaut(12))
        assertEquals("Après-midi", Ecole.libelleDemiJournee("apres_midi"))
    }

    @Test
    fun tous_presents_ne_touche_pas_aux_eleves_deja_pointes() {
        val avant = mapOf("e1" to SaisieAppel("absent", motif = "maladie"), "e2" to SaisieAppel("retard", "08:40"))
        val apres = Ecole.toutPresent(listOf("e1", "e2", "e3"), avant)
        assertEquals("absent", apres["e1"]?.statut)
        assertEquals("retard", apres["e2"]?.statut)
        assertEquals("present", apres["e3"]?.statut)
        assertTrue(Ecole.sansStatut(listOf("e1", "e2", "e3"), apres).isEmpty())
        assertEquals(listOf("e3"), Ecole.sansStatut(listOf("e1", "e3"), avant))
    }

    @Test
    fun les_lignes_envoyees_respectent_le_contrat_du_serveur() {
        val l = Ecole.lignesAEnvoyer(
            mapOf(
                "e1" to SaisieAppel("present", heure = "08:20", motif = "maladie"),
                "e2" to SaisieAppel("absent", motif = "maladie"),
                "e3" to SaisieAppel("retard", "8h45", "maladie"),
                "e4" to SaisieAppel(null),
            ),
        )
        assertEquals(3, l.size, "l'élève non pointé n'est pas envoyé")
        assertEquals(LigneAppelEcoleSaisie("e1", "present"), l[0], "un présent n'a ni heure ni motif")
        assertEquals(LigneAppelEcoleSaisie("e2", "absent", motif = "maladie"), l[1])
        assertEquals(LigneAppelEcoleSaisie("e3", "retard", heureArrivee = "08:45:00"), l[2], "un retard porte l'heure, pas de motif")
    }

    @Test
    fun un_retard_sans_heure_valide_est_refuse_avant_l_envoi() {
        val s = mapOf("e1" to SaisieAppel("retard", ""))
        assertEquals("Léo Durand : Heure d'arrivée au format 08:20.", Ecole.erreurSaisie(s, eleves))
        assertNull(Ecole.erreurSaisie(mapOf("e1" to SaisieAppel("retard", "08:40"), "e2" to SaisieAppel("absent")), eleves))
    }

    @Test
    fun le_resume_compte_les_attendus_seulement() {
        val s = mapOf("e1" to SaisieAppel("present"), "e2" to SaisieAppel("absent"), "e9" to SaisieAppel("present"))
        assertEquals("1 présent · 1 absent · 0 en retard · 1 à pointer", Ecole.resume(listOf("e1", "e2", "e3"), s))
        assertTrue(Ecole.confirmationCloture(listOf("e1"), s, "matin").startsWith("Clôturer l'appel du matin ?"))
    }

    @Test
    fun la_reouverture_exige_un_motif_code_connu() {
        assertTrue(Ecole.motifReouvertureValide("erreur_saisie"))
        assertFalse(Ecole.motifReouvertureValide("maladie"))
        assertTrue(Ecole.peutRouvrirAppel("direction"))
        assertFalse(Ecole.peutRouvrirAppel("prof"))
        assertFalse(Ecole.motifReouvertureValide("inconnu"))
        assertFalse(Ecole.motifReouvertureValide(""))
        assertFalse(Ecole.motifReouvertureValide("n'importe quoi"))
    }

    @Test
    fun le_cahier_journal_valide_et_trie_les_entrees() {
        assertNull(Ecole.erreurCahier(emptyList()))
        assertEquals("L'entrée 1 est vide : rédigez-la ou supprimez-la.", Ecole.erreurCahier(listOf(EntreeEdition(contenu = "  "))))
        assertNotNull(Ecole.erreurCahier(listOf(EntreeEdition(contenu = "x".repeat(2001)))))
        assertNull(Ecole.erreurCahier(listOf(EntreeEdition(contenu = "x".repeat(2000)))))
        assertNotNull(Ecole.erreurCahier(List(41) { EntreeEdition(contenu = "a") }))
        val envoi = Ecole.entreesAEnvoyer(
            listOf(
                EntreeEdition("apres_midi", "eps", " Course longue "),
                EntreeEdition("matin", "francais", "Dictée"),
                EntreeEdition("matin", "mathematiques", "Calcul mental"),
            ),
        )
        assertEquals(listOf("Dictée", "Calcul mental", "Course longue"), envoi.map { it.contenu })
        assertEquals("Mathématiques", Ecole.libelleDomaine("mathematiques"))
        assertEquals(13, Ecole.DOMAINES_CAHIER.size)
        assertTrue(Ecole.DOMAINES_CAHIER.all { Ecole.libelleDomaine(it) != it }, "chaque domaine a un libellé")
    }

    @Test
    fun le_livret_exige_tous_les_domaines_et_une_appreciation_pour_le_visa() {
        val l = LivretPeriode("e1", "a1", "T1", listOf("francais", "mathematiques"))
        assertFalse(Ecole.pretAViser(l, mapOf("francais" to "atteints"), "Bien"))
        assertFalse(Ecole.pretAViser(l, mapOf("francais" to "atteints", "mathematiques" to "depasses"), " "))
        assertTrue(Ecole.pretAViser(l, mapOf("francais" to "atteints", "mathematiques" to "depasses"), "Bien"))
        val c1 = listOf("langage", "eps", "arts", "mathematiques", "explorer_le_monde")
        val gsCp = l.copy(domainesAttendus = c1 + listOf("francais", "langues_vivantes", "emc", "sciences", "histoire_geographie", "numerique"))
        assertTrue(Ecole.pretAViser(gsCp, c1.associateWith { "atteints" }, "Bien"))
        assertFalse(Ecole.pretAViser(gsCp, mapOf("langage" to "atteints"), "Bien"))
        val lu = l.copy(positions = listOf(PositionLivret("francais", "atteints"), PositionLivret("mathematiques", "atteints")), appreciation = "Bien")
        val choixLus = Ecole.choixDepuis(lu)
        assertTrue(Ecole.visaPossible(lu, choixLus, "Bien "))
        assertFalse(Ecole.visaPossible(lu, choixLus + ("francais" to "depasses"), "Bien"))
        assertFalse(Ecole.visaPossible(lu, choixLus, "Autre"))
        assertEquals(mapOf("francais" to "depasses"), Ecole.choixModifies(lu, choixLus + ("francais" to "depasses")))
        assertFalse(Ecole.pretAViser(l.copy(vise = true), mapOf("francais" to "atteints", "mathematiques" to "depasses"), "Bien"))
        assertEquals(
            listOf(PositionLivret("francais", "atteints")),
            Ecole.positionsAEnvoyer(l.domainesAttendus, mapOf("francais" to "atteints", "hors_cycle" to "atteints")),
        )
        assertEquals("1 domaine sur 2 positionné.", Ecole.resumeLivret(l, mapOf("francais" to "atteints")))
        assertEquals("Livret visé par la direction.", Ecole.resumeLivret(l.copy(vise = true), emptyMap()))
        assertNull(Ecole.erreurAppreciation("x".repeat(600)))
        assertNotNull(Ecole.erreurAppreciation("x".repeat(601)))
        assertEquals(Ecole.MAITRISES.size, Ecole.MAITRISES.map { Ecole.libelleMaitrise(it) }.toSet().size)
    }

    @Test
    fun l_equipe_se_trie_par_fonction_et_dit_qui_est_en_poste() {
        val a = MembreEquipeClasse("m1", "u1", "atsem", "2026-09-01")
        val t = MembreEquipeClasse("m2", "u2", "titulaire", "2026-09-01", "2027-06-30")
        val r = MembreEquipeClasse("m3", "u3", "remplacant", "2026-12-14", "2026-12-18")
        assertEquals(listOf("m2", "m3", "m1"), Ecole.equipeTriee(listOf(a, t, r)).map { it.id })
        assertEquals("depuis le 01/09/2026", Ecole.periodeEquipe(a, fr))
        assertEquals("du 14/12/2026 au 18/12/2026", Ecole.periodeEquipe(r, fr))
        assertTrue(Ecole.enPoste(a, "2026-12-19"))
        assertFalse(Ecole.enPoste(r, "2026-12-19"))
        assertTrue(Ecole.enPoste(r, "2026-12-18"))
        assertEquals("Enseignant titulaire (vous)", Ecole.libelleMembre(t, "u2"))
        assertEquals("ATSEM", Ecole.libelleMembre(a, "u2"))
    }

    @Test
    fun les_classes_et_le_detail_decodent_la_reponse_du_referentiel() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /referentiel/mes-classes?jour=2026-12-19&premier_degre=true" to ReponseHttp(200,
                    """[{"id":"c1","annee_id":"a1","code":"CE1-A","libelle":"CE1 A","niveau":"CE1","effectif":24,"professeur_principal_id":null}]"""),
                "GET /referentiel/classes/c1?jour=2026-12-19" to ReponseHttp(200,
                    """{"classe":{"id":"c1","annee_id":"a1","code":"CE1-A","libelle":"CE1 A","niveau":"CE1","effectif":2},"jour":"2026-12-19",
                        "eleves":[{"id":"e1","nom":"Durand","prenom":"Léo","ine":null,"date_naissance":"2019-05-04","status":"actif"}],"services":[],"groupes":[]}"""),
            ),
        )
        val c = client(s)
        assertEquals("CE1 A", Ecole.titreClasse(c.mesClassesEcole("2026-12-19").single()))
        val d = c.classeEcole("c1", "2026-12-19")
        assertEquals("a1", d.classe.anneeId)
        assertEquals("Léo Durand", Ecole.nomEleve(d.eleves, "e1"))
    }

    private val appelJson = """{"id":"p1","classe_id":"c1","jour":"2026-12-19","demi_journee":"matin","cloture":false,
        "lignes":[{"eleve_id":"e1","statut":"retard","heure_arrivee":"08:35:00","motif":"inconnu"},{"eleve_id":"e2","statut":"absent","heure_arrivee":null,"motif":"maladie"}],
        "attendus":["e1","e2","e3"]}"""

    @Test
    fun l_appel_s_ouvre_se_saisit_se_cloture_et_se_rouvre_avec_les_bons_corps() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /ecoles/appels" to ReponseHttp(200, appelJson),
                "POST /ecoles/appels/p1/lignes" to ReponseHttp(200, appelJson),
                "POST /ecoles/appels/p1/cloturer" to ReponseHttp(200, appelJson.replace("\"cloture\":false", "\"cloture\":true")),
                "POST /ecoles/appels/p1/rouvrir" to ReponseHttp(200, appelJson),
            ),
        )
        val c = client(s)
        val appel = c.ouvrirAppelEcole("c1", "2026-12-19", "matin")
        assertEquals(listOf("e1", "e2", "e3"), appel.attendus)
        val saisies = Ecole.saisiesDepuis(appel)
        assertEquals(SaisieAppel("retard", "08:35", "inconnu"), saisies["e1"])
        assertEquals(SaisieAppel("absent", "", "maladie"), saisies["e2"])
        c.saisirAppelEcole("p1", Ecole.lignesAEnvoyer(Ecole.toutPresent(appel.attendus, saisies)))
        assertTrue(c.cloturerAppelEcole("p1").cloture)
        c.rouvrirAppelEcole("p1", "erreur_saisie")
        val corps = s.recues.map { it.methode + " " + it.url.removePrefix(FauxServeur.BASE) to it.corps }
        assertEquals("""{"classe_id":"c1","jour":"2026-12-19","demi_journee":"matin"}""", corps[0].second)
        assertEquals(
            """{"lignes":[{"eleve_id":"e1","statut":"retard","heure_arrivee":"08:35:00"},{"eleve_id":"e2","statut":"absent","motif":"maladie"},{"eleve_id":"e3","statut":"present"}]}""",
            corps[1].second,
        )
        assertEquals("""{"motif":"erreur_saisie"}""", corps[3].second)
        assertTrue(s.recues.all { it.entetes["Idempotency-Key"] == "cle-neuve" || it.methode == "GET" })
    }

    @Test
    fun le_cahier_journal_se_lit_vide_s_ecrit_en_put_et_se_vise() = runTest {
        val page = """{"id":"j1","classe_id":"c1","jour":"2026-12-19","visee":false,"entrees":[{"rang":2,"demi_journee":"matin","domaine":"eps","contenu":"Course"},{"rang":1,"demi_journee":"matin","domaine":"francais","contenu":"Dictée"}]}"""
        val s = FauxServeur(
            mapOf(
                "GET /ecoles/classes/c1/cahier-journal/2026-12-18" to ReponseHttp(200, "null"),
                "GET /ecoles/classes/c1/cahier-journal/2026-12-19" to ReponseHttp(200, page),
                "PUT /ecoles/classes/c1/cahier-journal/2026-12-19" to ReponseHttp(200, page),
                "POST /ecoles/cahier-journal/j1/viser" to ReponseHttp(200, page.replace("\"visee\":false", "\"visee\":true")),
            ),
        )
        val c = client(s)
        assertNull(c.cahierJournal("c1", "2026-12-18"))
        assertEquals("Aucune page pour ce jour.", Ecole.resumeCahier(null))
        val p = c.cahierJournal("c1", "2026-12-19")
        assertNotNull(p)
        assertEquals(listOf("Dictée", "Course"), Ecole.editionDepuis(p).map { it.contenu }, "ordre du rang")
        c.ecrireCahierJournal("c1", "2026-12-19", Ecole.entreesAEnvoyer(Ecole.editionDepuis(p)))
        assertEquals(
            """{"entrees":[{"demi_journee":"matin","domaine":"francais","contenu":"Dictée"},{"demi_journee":"matin","domaine":"eps","contenu":"Course"}]}""",
            s.recues.last().corps,
        )
        assertTrue(c.viserCahierJournal("j1").visee)
        assertEquals("2 entrées · à viser par la direction.", Ecole.resumeCahier(p))
    }

    @Test
    fun le_livret_se_lit_se_positionne_s_apprecie_et_se_vise() = runTest {
        val livret = """{"eleve_id":"e1","annee_id":"a1","periode":"T1","domaines_attendus":["francais","mathematiques"],"positions":[{"domaine":"francais","maitrise":"atteints"}],"appreciation":null,"vise":false}"""
        val base = "/ecoles/livret/a1/e1/T1"
        val s = FauxServeur(
            mapOf(
                "GET $base" to ReponseHttp(200, livret),
                "PUT $base/positions" to ReponseHttp(200, livret),
                "PUT $base/appreciation" to ReponseHttp(200, livret.replace("null", "\"Bon début\"")),
                "POST $base/viser" to ReponseHttp(200, livret.replace("\"vise\":false", "\"vise\":true")),
            ),
        )
        val c = client(s)
        val l = c.livretEcole("a1", "e1", "T1")
        assertEquals(mapOf("francais" to "atteints"), Ecole.choixDepuis(l))
        c.positionnerLivretEcole("a1", "e1", "T1", Ecole.positionsAEnvoyer(l.domainesAttendus, Ecole.choixDepuis(l) + ("mathematiques" to "depasses")))
        assertEquals("""{"positions":[{"domaine":"francais","maitrise":"atteints"},{"domaine":"mathematiques","maitrise":"depasses"}]}""", s.recues.last().corps)
        assertEquals("Bon début", c.apprecierLivretEcole("a1", "e1", "T1", "Bon début").appreciation)
        assertEquals("""{"appreciation":"Bon début"}""", s.recues.last().corps)
        assertTrue(c.viserLivretEcole("a1", "e1", "T1").vise)
    }

    @Test
    fun l_equipe_decode_la_reponse_du_serveur() = runTest {
        val s = FauxServeur(
            mapOf("GET /ecoles/classes/c1/equipe" to ReponseHttp(200,
                """[{"id":"m1","user_id":"u1","fonction":"titulaire","du":"2026-09-01","au":null},{"id":"m2","user_id":"u2","fonction":"atsem","du":"2026-09-01","au":"2027-06-30"}]""")),
        )
        val e = client(s).equipeClasseEcole("c1")
        assertEquals(2, e.size)
        assertNull(e[0].au)
        assertEquals("ATSEM", Ecole.libelleFonction(e[1].fonction))
    }

    @Test
    fun un_refus_du_serveur_est_remonte_tel_quel() = runTest {
        val s = FauxServeur(mapOf("POST /ecoles/appels" to ReponseHttp(403, "interdit")))
        val e = runCatching { client(s).ouvrirAppelEcole("c1", "2026-12-19", "matin") }.exceptionOrNull()
        assertTrue(e is ErreurApi.Interdit, "403 : $e")
    }

    @Test
    fun retardsDuTableauEtBilanDeCycle() {
        val c = { m: String, a: String -> ClasseTableau("c", "CP", 20, m, a) }
        assertEquals("Aucun appel en retard.", Ecole.resumeRetards(listOf(c("fait", "a_faire"))))
        assertEquals("2 appels en retard.", Ecole.resumeRetards(listOf(c("en_retard", "en_retard"))))
        assertEquals("Bilan de fin de cycle", Ecole.libellePeriode("BF"))
    }

    @Test
    fun photoEtMotAuxFamilles() {
        assertEquals("Choisissez une photo.", EcolePhotos.erreur(false, "", true))
        assertEquals("Confirmez qu'aucun autre enfant n'est reconnaissable.", EcolePhotos.erreur(true, "Sortie", false))
        assertNull(EcolePhotos.erreur(true, "Sortie", true))
        assertEquals("Le mot est écrit pour 2 élèves.", EcolePhotos.phraseBilan(MotClasseBilan(listOf("a", "b"))))
    }
}

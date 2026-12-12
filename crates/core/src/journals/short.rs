//! A journal's name cut short as PubMed writes it (`Nature Genetics` → `Nat Genet`), for a citation that has to
//! be short: a slide, a line sent to somebody.
//!
//! Word by word, by the list below (ISO 4's word abbreviations, without their full stops, as the NLM has them).
//! All of a name or none of it: a name with a word the list does not know stays in full, since half a name cut
//! short is one nobody looks up. A name of one word is never cut (`Nature`, `Bioinformatics`).

use super::{key, plain};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Words and what they are cut to, `words>short`: several words of one stem stand before one short form.
const CUT: &str = "
academy>Acad adolescent>Adolesc addiction>Addict advanced,advances>Adv african>Afr agricultural,agriculture>Agric
agronomy>Agron american,america>Am analysis,analytical>Anal anatomy>Anat anesthesia>Anesth anesthesiology>Anesthesiol
angewandte>Angew animal>Anim annals>Ann annual>Annu antimicrobial>Antimicrob applications,applied>Appl aquaculture>Aquac
aquatic>Aquat archives>Arch assessment>Assess association>Assoc australian>Aust autoimmunity>Autoimmun
behavior,behaviour,behavioral,behavioural>Behav biochemical,biochemistry>Biochem biochimica>Biochim biodiversity>Biodivers
bioengineering>Bioeng biological,biology>Biol biomedical,biomedicine>Biomed biophysica,biophysical,biophysics>Biophys
bioresource>Bioresour bioscience,biosciences>Biosci biotechnology>Biotechnol botanical,botany>Bot breeding>Breed british>Br
bulletin>Bull canadian>Can cardiology>Cardiol cardiovascular>Cardiovasc catalysis>Catal cellular>Cell change>Chang
chemical,chemistry,chemie>Chem chemotherapy>Chemother chinese>Chin circulation>Circ climate>Clim clinical,clinics>Clin
cognitive>Cogn college>Coll communication,communications>Commun comparative>Comp computational,computer>Comput
conservation>Conserv critical>Crit current>Curr delivery>Deliv dental,dentistry>Dent dermatology>Dermatol design>Des
development,developmental>Dev diagnostic>Diagn differentiation>Differ digital>Digit disabilities,disability>Disabil
discovery>Discov disease,diseases>Dis disorders>Disord diversity>Divers ecological,ecology>Ecol economics>Econ
ecosystems>Ecosyst edition>Ed education>Educ emergency,emerging>Emerg endocrine>Endocr endocrinology>Endocrinol
endoscopy>Endosc engineering>Eng entomology>Entomol environment,environmental>Environ epidemiology>Epidemiol european>Eur
evidence>Evid evolution,evolutionary>Evol exercise>Exerc experimental>Exp failure>Fail family>Fam fisheries>Fish
frontiers>Front function,functional>Funct gastroenterology>Gastroenterol general>Gen genetic,genetics>Genet
geriatric,geriatrics>Geriatr gerontology>Gerontol global>Glob gynecology>Gynecol haematology>Haematol haemostasis>Haemost
hazardous>Hazard healthcare>Healthc hematology>Hematol hemostasis>Hemost hepatology>Hepatol hospital>Hosp human>Hum
hypertension>Hypertens immunity>Immun immunological,immunology>Immunol industrial>Ind infection,infectious>Infect
inflammation>Inflamm informatics>Inform information>Inf innovation>Innov inorganic>Inorg integrative>Integr
intelligence>Intell interactions>Interact interdisciplinary>Interdiscip internal>Intern international>Int
interventional>Interv investigation>Invest journal>J laboratory>Lab language>Lang letters>Lett machine>Mach magnetic>Magn
management>Manag marine>Mar material,materials>Mater mathematical>Math maxillofacial>Maxillofac mechanisms>Mech
medica,medical,medicinal,medicine>Med mental>Ment metabolic,metabolism>Metab metals>Met microbial>Microb
microbiology>Microbiol molecular>Mol movement>Mov nanotechnology>Nanotechnol national>Natl natural,nature>Nat
nephrology>Nephrol network>Netw neurobiology>Neurobiol neurological,neurology>Neurol neuroscience,neurosciences>Neurosci
neurosurgery>Neurosurg nuclear>Nucl nursing>Nurs nutrition,nutritional>Nutr obesity>Obes obstetrics>Obstet
occupational>Occup oncology>Oncol ophthalmology>Ophthalmol opinion>Opin organic>Org orthopaedic>Orthop palliative>Palliat
parasitology>Parasitol pathogens>Pathog pathology>Pathol pediatric,pediatrics>Pediatr perspectives>Perspect
pharmaceutical,pharmaceutics,pharmacy>Pharm pharmacological,pharmacology>Pharmacol physical,physics>Phys
physiological,physiology>Physiol phytologist>Phytol plastic>Plast polymer,polymers>Polym population>Popul practice>Pract
precision>Precis prevention,preventive>Prev primary>Prim proceedings>Proc processing>Process progress>Prog protection>Prot
psychiatric>Psychiatr psychology>Psychol psychopharmacology>Psychopharmacol pulmonary>Pulm quality>Qual quarterly>Q
radiation>Radiat radiology>Radiol reconstructive>Reconstr regenerative,regeneration>Regen regional>Reg
rehabilitation>Rehabil reports>Rep reproduction,reproductive>Reprod research>Res resistance>Resist resonance>Reson
resources>Resour respiratory>Respir review,reviews>Rev rheumatology>Rheumatol royal>R safety>Saf scandinavian>Scand
science,sciences,scientific>Sci seminars>Semin services>Serv signaling>Signal social,society>Soc spectroscopy>Spectrosc
statistics>Stat structural>Struct studies>Stud surface>Surf surgery,surgical>Surg sustainable,sustainability>Sustain
synthesis>Synth systematic,systematics,systems>Syst targeted>Target technologies,technology>Technol
therapeutic,therapeutics,therapies,therapy>Ther thoracic>Thorac thrombosis>Thromb topics>Top toxicology>Toxicol
transactions>Trans transduction>Transduct translational>Transl transplantation>Transplant treatment>Treat tropical>Trop
university>Univ urology>Urol vascular>Vasc veterinary>Vet virology>Virol wildlife>Wildl zoological,zoology>Zool
affective>Affect artificial>Artif composites>Compos comprehensive>Compr computers>Comput crystal>Cryst
dynamics>Dyn economic>Econ educational>Educ electrochemical>Electrochem electronics>Electron evaluation>Eval
geology>Geol geophysical>Geophys history>Hist horticulture>Hortic hydrology>Hydrol interventions>Interv learning>Learn
manufacturing>Manuf mathematics>Math mechanical,mechanics>Mech networks>Netw numerical>Numer organization>Organ planning>Plan
political>Polit pollution>Pollut poultry>Poult psychological>Psychol related>Relat robotics>Robot security>Secur sensing>Sens
sexual>Sex sociology>Sociol software>Softw spectrometry>Spectrom statistical>Stat thermal>Therm transportation>Transp vision>Vis
plos>PLoS acs>ACS aids>AIDS bmc>BMC bmj>BMJ dna>DNA embo>EMBO faseb>FASEB febs>FEBS fems>FEMS hiv>HIV ieee>IEEE isme>ISME
jacc>JACC jama>JAMA jci>JCI jco>JCO jmir>JMIR npj>npj rna>RNA rsc>RSC
";

/// Words written out in a short name as well: those the NLM does not cut. Not a word left out of `CUT` because
/// its short form is not sure: one of those leaves the name in full.
const WHOLE: &str = "
access acids acta activity agents aging alcohol allergy arthritis asia asian asthma autophagy basic bioinformatics
biomaterials blood bone brain breast cancer carbon care cell cells chest child chronic community control crop data death
diabetes drug drugs energy epigenetics expert eye fish food foods forum gene genes genome genomics growth gut head health
heart imaging indian insect insights intensive interface interfaces joint kidney korean law life liver lung metabolomics
methods microbes microbiome nano nanoscale neck neonatal neural neuron new nucleic nutrients one open oral outcomes pain
patient plant plants policy protein proteomics psychiatry public risk signal skin sleep small soil spine sport sports stem
stress stroke targets theory tissue today total toxins trauma trends tumor vaccines virus viruses water world
autism colloid dairy earth future green lancet mass meat nanomedicine nonlinear pest photonics power quantum remote sensors
solid space state urban work
";

/// Names the NLM cuts otherwise than word by word, by their `key`.
const NAMES: [(&str, &str); 7] = [
    ("new england journal of medicine", "N Engl J Med"),
    ("proceedings of the national academy of sciences", "Proc Natl Acad Sci U S A"),
    ("proceedings of the national academy of sciences of the united states of america", "Proc Natl Acad Sci U S A"),
    ("angewandte chemie international edition", "Angew Chem Int Ed Engl"),
    ("briefings in bioinformatics", "Brief Bioinform"),
    ("lancet", "Lancet"),
    ("bmj", "BMJ"),
];

/// Words a short name leaves out.
const LEFT_OUT: [&str; 7] = ["of", "the", "and", "in", "for", "on", "to"];

fn words() -> &'static HashMap<&'static str, &'static str> {
    static WORDS: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    // A word of `WHOLE` has no short form: the empty one.
    WORDS.get_or_init(|| WHOLE.split_whitespace().map(|word| (word, "")).chain(CUT.split_whitespace().filter_map(|row| row.split_once('>')).flat_map(|(long, short)| long.split(',').map(move |word| (word, short)))).collect())
}

/// `water`, `WATER` → `Water`.
fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
}

/// The name cut short, or as it is where it cannot be: one of one word, one with a word not known, one that is
/// short already (`Nat. Genet.`, whose full stops go). What PubMed adds to a name (`Science (New York, N.Y.)`)
/// goes with it.
pub fn short(name: &str) -> String {
    let name = name.trim();
    let bare = plain(name).unwrap_or(name);
    let known = key(bare);
    if let Some((_, short)) = NAMES.iter().find(|(long, _)| *long == known) { return short.to_string() }
    let parts: Vec<&str> = known.split(' ').filter(|word| !LEFT_OUT.contains(word)).collect();
    let cut: Option<Vec<String>> = parts
        .iter()
        .map(|word| match words().get(word) {
            Some(&"") => Some(capital(word)),
            Some(short) => Some(short.to_string()),
            // The letter of a section: `Journal of Physics B`.
            None if word.len() == 1 => Some(word.to_uppercase()),
            None => None,
        })
        .collect();
    match cut {
        Some(cut) if cut.len() > 1 => cut.join(" "),
        // Not a name's own full stop (`Proteins: Structure…`): those after words cut short.
        _ => bare.split_whitespace().map(|word| word.strip_suffix('.').unwrap_or(word)).collect::<Vec<_>>().join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::{CUT, WHOLE, short};
    use crate::journals;

    #[test]
    fn names_are_cut_as_pubmed_cuts_them() {
        for (name, wanted) in [
            ("Nature Genetics", "Nat Genet"),
            ("NATURE GENETICS", "Nat Genet"),
            ("Nature genetics", "Nat Genet"),
            ("Nature Reviews Molecular Cell Biology", "Nat Rev Mol Cell Biol"),
            ("Nature Structural & Molecular Biology", "Nat Struct Mol Biol"),
            ("The New England Journal of Medicine", "N Engl J Med"),
            ("Proceedings of the National Academy of Sciences", "Proc Natl Acad Sci U S A"),
            ("Journal of the American Chemical Society", "J Am Chem Soc"),
            ("American Journal of Respiratory and Critical Care Medicine", "Am J Respir Crit Care Med"),
            ("The Plant Cell", "Plant Cell"),
            ("Water research", "Water Res"),
            ("Nucleic Acids Research", "Nucleic Acids Res"),
            ("PLOS ONE", "PLoS One"),
            ("BMC Genomics", "BMC Genomics"),
            ("The Lancet Oncology", "Lancet Oncol"),
            ("IEEE Transactions on Pattern Analysis and Machine Intelligence", "IEEE Transactions on Pattern Analysis and Machine Intelligence"),
            ("npj Precision Oncology", "npj Precis Oncol"),
            ("Advanced science (Weinheim, Baden-Wurttemberg, Germany)", "Adv Sci"),
        ] {
            assert_eq!(short(name), wanted, "{name}");
        }
    }

    #[test]
    fn a_name_that_cannot_be_cut_stays() {
        // One word; a word the list has not; short already; Chinese; nothing.
        for name in ["Nature", "Bioinformatics", "eLife", "Journal of Nonsense Verse", "Nat Genet", "中国科学", ""] { assert_eq!(short(name), name) }
        assert_eq!(short("Nat. Genet."), "Nat Genet");
        assert_eq!(short("The Lancet"), "Lancet");
        assert_eq!(short("Science (New York, N.Y.)"), "Science");
    }

    #[test]
    fn a_short_name_is_still_the_journals() {
        // Each word's short form is that word's letters in order, so that `journals::find` knows the name again.
        for row in CUT.split_whitespace() {
            let (long, cut) = row.split_once('>').unwrap_or_else(|| panic!("{row}"));
            for word in long.split(',') { assert!(super::super::shortens(&cut.to_lowercase(), word), "{word} > {cut}") }
        }
        let listed: Vec<&str> = WHOLE.split_whitespace().chain(CUT.split_whitespace().flat_map(|row| row.split('>').next().unwrap().split(','))).collect();
        let mut once = listed.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), listed.len(), "a word stands twice");
        for name in ["Nature Genetics", "Journal of Biological Chemistry", "Nature Communications", "American Journal of Human Genetics"] { assert_eq!(journals::find(&short(name)), journals::find(name), "{name}") }
    }

    #[test]
    #[ignore = "a count to look at when the lists change: -- --ignored --nocapture leading_journals"]
    fn leading_journals() {
        let leading: Vec<&str> = journals::table().journals.iter().filter(|journal| journal.quartile == "Q1" && journal.cas.is_some_and(|zone| zone <= 2)).map(|journal| journal.name()).filter(|name| name.contains(' ')).collect();
        let mut missing: std::collections::HashMap<String, usize> = Default::default();
        let mut cut = 0;
        for name in &leading {
            let unknown: Vec<String> = journals::key(name).split(' ').filter(|word| word.len() > 1 && !super::LEFT_OUT.contains(word) && !super::words().contains_key(word)).map(str::to_string).collect();
            if unknown.is_empty() { cut += 1 }
            for word in unknown { *missing.entry(word).or_default() += 1 }
        }
        let mut missing: Vec<(String, usize)> = missing.into_iter().collect();
        missing.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        println!("{cut} of {} cut; missing: {:?}", leading.len(), &missing[..missing.len().min(150)]);
    }
}
